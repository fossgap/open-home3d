//! Read an explicit, unambiguous product price. Never execute a page or
//! guess a price from surrounding text, unrelated offers or price ranges.
use home_model::{Result, estimate::valid_code};
use serde_json::Value;

const MISSING: &str = "No single price and currency found. Try a product price feed.";
const AMBIGUOUS: &str = "Multiple prices found. Link to one product variant.";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    pub price: f64,
    pub currency: String,
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let value = if let Some((whole, fraction)) = text.split_once(',') {
        // A single comma followed by one or two digits is a decimal
        // separator. Do not guess whether "1,200" means 1.2 or 1200.
        if whole.is_empty()
            || !(1..=2).contains(&fraction.len())
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        format!("{whole}.{fraction}").parse::<f64>().ok()?
    } else {
        text.parse::<f64>().ok()?
    };
    (0.0..=1e9).contains(&value).then_some(value)
}

fn currency(code: &str) -> Option<String> {
    let normalized = code.trim().to_ascii_uppercase();
    valid_code(&normalized).then_some(normalized)
}

fn price(text: &str, code: &str) -> Option<Offer> {
    Some(Offer {
        price: number(text)?,
        currency: currency(code)?,
    })
}

fn collect(json: &Value, found: &mut Vec<Offer>) {
    if found.len() > 128 {
        return;
    }
    match json {
        Value::Array(values) => {
            for item in values {
                collect(item, found);
            }
        }
        Value::Object(_) => {
            let code = json["priceCurrency"]
                .as_str()
                .or_else(|| json["currency"].as_str());
            if let Some(code) = code {
                let amount = &json["price"];
                let offer = match amount {
                    Value::Number(number) => price(&number.to_string(), code),
                    Value::String(s) => price(s, code),
                    _ => None,
                };
                if let Some(offer) = offer {
                    found.push(offer);
                }
            }
            for key in [
                "@graph",
                "mainEntity",
                "product",
                "offers",
                "priceSpecification",
            ] {
                if let Some(field) = json.get(key) {
                    collect(field, found);
                }
            }
        }
        _ => {}
    }
}

/// Attribute scanner for the short script and meta start tags only. A
/// malformed attribute cannot consume content outside its own tag.
fn attribute<'a>(mut tag: &'a str, wanted: &str) -> Option<&'a str> {
    while !tag.is_empty() {
        tag = tag.trim_start();
        let k = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(tag.len());
        let name = &tag[..k];
        tag = tag[k..].trim_start();
        let Some(value) = tag.strip_prefix('=') else {
            continue;
        };
        tag = value.trim_start();
        let end;
        let result;
        if let Some(ch @ ('\'' | '"')) = tag.chars().next() {
            tag = &tag[1..];
            end = tag.find(ch)?;
            result = &tag[..end];
            tag = &tag[end + 1..];
        } else {
            end = tag.find(char::is_whitespace).unwrap_or(tag.len());
            result = &tag[..end];
            tag = &tag[end..];
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(result);
        }
    }
    None
}

fn remember<T: PartialEq>(previous: &mut Option<T>, value: T) -> Result<()> {
    if previous.as_ref().is_some_and(|p| *p != value) {
        return Err(AMBIGUOUS.into());
    }
    *previous = Some(value);
    Ok(())
}

fn html(text: &str, found: &mut Vec<Offer>) -> Result<()> {
    let lower = text.to_ascii_lowercase();
    let mut pos = 0;
    let mut amount = None;
    let mut code = None;
    while let Some(open) = lower[pos..].find('<') {
        pos += open + 1;
        if lower[pos..].starts_with("!--") {
            let Some(end) = lower[pos..].find("-->") else {
                break;
            };
            pos += end + 3;
            continue;
        }
        let is_tag = |name| {
            lower[pos..]
                .strip_prefix(name)
                .is_some_and(|tail| tail.starts_with('>') || tail.starts_with(char::is_whitespace))
        };
        let script = is_tag("script");
        if !script && !is_tag("meta") {
            continue;
        }
        let Some(end) = lower[pos..].find('>') else {
            break;
        };
        let tag = &text[pos..pos + end];
        pos += end + 1;
        if script {
            let Some(close) = lower[pos..].find("</script") else {
                break;
            };
            if end < 4096
                && attribute(tag, "type")
                    .is_some_and(|s| s.eq_ignore_ascii_case("application/ld+json"))
                && let Ok(json) = serde_json::from_str(&text[pos..pos + close])
            {
                collect(&json, found);
            }
            pos += close + 8;
        } else if end < 4096 {
            let prop = attribute(tag, "property").or_else(|| attribute(tag, "itemprop"));
            if let (Some(key), Some(content)) = (prop, attribute(tag, "content")) {
                match key.to_ascii_lowercase().as_str() {
                    "price" | "product:price:amount" | "og:price:amount" => {
                        remember(&mut amount, number(content).ok_or(MISSING)?)?;
                    }
                    "pricecurrency" | "product:price:currency" | "og:price:currency" => {
                        remember(&mut code, currency(content).ok_or(MISSING)?)?;
                    }
                    _ => continue,
                }
            }
        }
        if found.len() > 128 {
            break;
        }
    }
    // Product metadata can contain the currency once and several variant
    // prices in any order. Never silently pick the first or the last one.
    if found.iter().any(|q| {
        amount.is_some_and(|v| v != q.price) || code.as_ref().is_some_and(|c| *c != q.currency)
    }) {
        return Err(AMBIGUOUS.into());
    }
    if let (Some(price), Some(currency)) = (amount, code) {
        found.push(Offer { price, currency });
    }
    Ok(())
}

pub(super) fn parse(data: &[u8]) -> Result<Offer> {
    let text = std::str::from_utf8(data)
        .map_err(|_| MISSING)?
        .trim_start_matches('\u{feff}')
        .trim_start();
    let mut choices = vec![];
    if text.starts_with('<') {
        html(text, &mut choices)?;
    } else {
        collect(
            &serde_json::from_str(text).map_err(|_| MISSING)?,
            &mut choices,
        );
    }
    let first = choices.first().ok_or(MISSING)?;
    if choices.len() > 128 || choices.iter().any(|q| q != first) {
        return Err(AMBIGUOUS.into());
    }
    Ok(first.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prices_from_json_product_pages_and_meta() {
        let expected = Offer {
            price: 18.75,
            currency: "EUR".into(),
        };
        for source in [
            r#"{"price":18.75,"currency":"eur"}"#,
            r#"{"price":"18,75","currency":"EUR"}"#,
            r#"{"@graph":[{"@type":"Product","offers":{"priceCurrency":"EUR","price":"18.75"}}]}"#,
            r#"<html><script>window.unrelated=4.99</script><script data-id='7' type="application/ld+json">{"offers":[{"price":"18.75","priceCurrency":"EUR"}]}</script></html>"#,
            r#"<META content='18.75' property="product:price:amount"><meta property="product:price:currency" content="EUR">"#,
            r#"<meta itemprop=priceCurrency content=EUR><meta itemprop=price content=18.75>"#,
            r#"<meta itemprop=price content=18.75><meta itemprop=price content=18,75><meta itemprop=priceCurrency content=eur>"#,
        ] {
            assert_eq!(parse(source.as_bytes()).unwrap(), expected);
        }
    }
    #[test]
    fn refuses_ambiguous_malformed_or_unsupported_quotes() {
        for source in [
            r#"{"price":"NaN","currency":"EUR"}"#,
            r#"{"price":"1,200","currency":"EUR"}"#,
            r#"{"price":-1,"currency":"EUR"}"#,
            r#"{"price":"34.50"}"#,
            r#"{"price":3,"currency":"XX"}"#,
            r#"{"offers":[{"price":"8.99","priceCurrency":"EUR"},{"price":9,"priceCurrency":"EUR"}]}"#,
            r#"{"offers":{"lowPrice":1,"highPrice":100,"priceCurrency":"EUR"}}"#,
            r#"<meta  =  bad><b>€ 34.00</b>"#,
            r#"<meta itemprop=price content=12><meta itemprop=price content=14><meta itemprop=priceCurrency content=eur>"#,
            r#"<meta itemprop=priceCurrency content=eur><meta itemprop=price content=12><meta itemprop=priceCurrency content=USD>"#,
            r#"<meta itemprop=price content=10><script type='application/ld+json'>{"price":5,"currency":"EUR"}</script>"#,
            r#"<metadata itemprop=price content=14><meta itemprop=priceCurrency content=eur>"#,
            r#"<!--<script type="application/ld+json">{"price":5,"currency":"EUR"}</script>-->"#,
        ] {
            assert!(parse(source.as_bytes()).is_err());
        }
    }
}

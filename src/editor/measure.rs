//! Parse typed lengths in project display units or with an explicit unit.
//! Retain decimal millimetres until the editor is ready to change the model.
fn number(s: &str) -> Option<f64> {
    let parse = |s: &str| {
        s.trim()
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.)
    };
    let s = s.trim();
    if let Some((whole, fraction)) = s.split_at_checked(s.char_indices().last()?.0) {
        let n = match fraction {
            "¼" => 0.25,
            "½" => 0.5,
            "¾" => 0.75,
            "⅛" => 0.125,
            "⅜" => 0.375,
            "⅝" => 0.625,
            "⅞" => 0.875,
            "⅓" => 1. / 3.,
            "⅔" => 2. / 3.,
            _ => 0.,
        };
        if n > 0. {
            return Some(if whole.is_empty() {
                n
            } else {
                parse(whole)? + n
            });
        }
    }
    let Some((a, b)) = s.split_once('/') else {
        return parse(s);
    };
    let (whole, n) = match a.trim().rsplit_once(char::is_whitespace) {
        Some((w, n)) => (parse(w)?, parse(n)?),
        None => (0., parse(a)?),
    };
    let d = parse(b)?;
    (d > 0.).then_some(whole + n / d)
}

pub(super) fn length(s: &str, imperial: bool) -> Option<f64> {
    let text = s
        .trim()
        .to_ascii_lowercase()
        .replace(['′', '’'], "'")
        .replace('″', "\"")
        .replace('−', "-")
        .replace(',', ".")
        .replace(['\u{2009}', '\u{202f}'], "");
    let (sign, s) = text
        .strip_prefix('-')
        .map_or((1., text.as_str()), |v| (-1., v.trim()));
    let mm = if let Some((ft, rest)) = s.split_once('\'').or_else(|| s.split_once("ft")) {
        let rest = rest.trim();
        let other = if rest.is_empty() {
            0.
        } else {
            number(
                rest.strip_suffix('"')
                    .or_else(|| rest.strip_suffix("in"))
                    .unwrap_or(rest),
            )?
        };
        (number(ft)? * 12. + other) * 25.4
    } else {
        let (amount, scale) = [
            ("mm", 1.),
            ("cm", 10.),
            ("m", 1000.),
            ("in", 25.4),
            ("\"", 25.4),
        ]
        .into_iter()
        .find_map(|(unit, scale)| s.strip_suffix(unit).map(|v| (v, scale)))
        .unwrap_or((s, if imperial { 25.4 } else { 1. }));
        number(amount)? * scale
    };
    mm.is_finite().then_some(sign * mm)
}

/// Budget fields accept decimal commas (including pasted French amounts)
/// as well as a point on the numeric keypad. Mixed separators use the
/// rightmost separator as the decimal mark.
pub(super) fn amount(text: &str) -> Option<f64> {
    let raw = text.replace(char::is_whitespace, "");
    let value = match (raw.rfind(','), raw.rfind('.')) {
        (Some(c), Some(d)) if c < d => raw.replace(',', ""),
        (Some(_), Some(_)) => raw.replace('.', "").replace(',', "."),
        (Some(_), None) => raw.replace(',', "."),
        _ => raw,
    };
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_numbers_accept_comma_and_decimal_point() {
        for value in ["1 234,50", "1.234,50", "1,234.50", "1234.5", "1234,50"] {
            assert_eq!(amount(value), Some(1234.50));
        }
        for bad in ["", "NaN", "inf", "0,0,1"] {
            assert_eq!(amount(bad), None);
        }
    }
    #[test]
    fn typed_metric_imperial_and_fractions() {
        for (s, imp, mm) in [
            ("12", false, 12.),
            ("12", true, 304.8),
            ("1,5 m", true, 1500.),
            ("120 cm", false, 1200.),
            ("-3' 6 1/4\"", false, -1073.15),
            ("−3′ 6.25″", true, -1073.15),
            ("3′ 6¼″", false, 1073.15),
            ("⅞″", false, 22.225),
            ("2ft 3in", false, 685.8),
            ("1/2 in", false, 12.7),
            ("1\u{2009}100 mm", true, 1100.),
            ("-1 1/2 in", false, -38.1),
        ] {
            assert!((length(s, imp).unwrap() - mm).abs() < 1e-8, "{s}");
        }
        for s in [
            "", "NaN", "inf", "1/0", "7' 2m", "1ft -6in", "3 4", "1 mm cm", "3m 5",
        ] {
            assert!(length(s, false).is_none(), "{s}");
        }
    }
}

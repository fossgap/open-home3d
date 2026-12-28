use super::*;
use crate::chat::config::Api;
use crate::chat::search::responses_api;
use PriceRange::*;

fn market() -> Market {
    Market {
        country: "FR".into(),
        city: "Lyon".into(),
    }
}
fn product() -> Product {
    Product {
        name: "Dining chair".into(),
        kind: "Furniture",
        details: "Oak".into(),
        unit: "item",
    }
}

const SOURCE: &str = "https://shop.example/fr/products/oak?sku=71";

fn listing() -> Value {
    json!({"id":1, "tier":"mid-range", "unit":"item", "title":"Chair, oak", "supplier":"Atelier", "country":"FR",
        "url":SOURCE, "price":41.9, "currency":"EUR"})
}

fn responses(offers: &Value) -> Value {
    json!({"status":"completed","output":[
        {"type":"web_search_call","status":"completed","action":{"type":"search","sources":[
            {"type":"url","url":format!("{SOURCE}&utm_source=openai")}]}},
        {"type":"message","role":"assistant","content":[
            {"type":"output_text","text":json!({"offers":offers}).to_string()}]}]})
}
fn results(offers: Value) -> Listings {
    parse(
        &responses(&offers),
        true,
        &market(),
        MidRange,
        &[product()],
        None,
    )
    .unwrap()
}

#[test]
fn web_search_requests_only_include_a_coarse_market_tiers_and_products() {
    for api in [Api::Responses, Api::Chat] {
        let p = Profile {
            api,
            model: "shop".into(),
            instructions: "secret preference".into(),
            ..Profile::default()
        };
        let (endpoint, body) = request(&p, &market(), MidRange, &[product()]);
        let serialized = body.to_string();
        for private in [
            "secret preference",
            "get_project",
            "inspect_objects",
            "propose_edits",
            "latitude",
            "longitude",
            "previous_response_id",
        ] {
            assert!(!serialized.contains(private), "{private}");
        }
        let query = if api == Api::Responses {
            assert_eq!(endpoint, "responses");
            assert_eq!(body["tools"][0]["type"], "web_search");
            assert_eq!(body["tools"][0]["external_web_access"], true);
            assert_eq!(body["tool_choice"], "required");
            assert_eq!(body["store"], false);
            assert_eq!(body["include"][0], "web_search_call.action.sources");
            assert_eq!(
                body["tools"][0]["user_location"],
                json!({"type":"approximate","country":"FR","city":"Lyon"})
            );
            &body["input"]
        } else {
            assert_eq!(endpoint, "chat/completions");
            assert_eq!(
                body["web_search_options"]["user_location"],
                json!({"type":"approximate","approximate":{"country":"FR","city":"Lyon"}})
            );
            assert_eq!(body["messages"].as_array().unwrap().len(), 2);
            &body["messages"][1]["content"]
        };
        assert_eq!(body["stream"], false);
        assert_eq!(
            serde_json::from_str::<Value>(query.as_str().unwrap()).unwrap(),
            json!({
                "market":{"country":"FR","city":"Lyon"}, "tiers":["mid-range"], "products":[{"id":1,"product":{
                    "kind":"Furniture","name":"Dining chair","details":"Oak","unit":"item"
                }}]
            })
        );
        let (_, country_only) = request(
            &p,
            &Market {
                city: String::new(),
                ..market()
            },
            MidRange,
            &[product()],
        );
        let (place, data) = if api == Api::Responses {
            (
                &country_only["tools"][0]["user_location"],
                &country_only["input"],
            )
        } else {
            (
                &country_only["web_search_options"]["user_location"]["approximate"],
                &country_only["messages"][1]["content"],
            )
        };
        assert!(place.get("city").is_none());
        assert_eq!(
            serde_json::from_str::<Value>(data.as_str().unwrap()).unwrap()["market"],
            json!({"country":"FR"})
        );
    }
}

#[test]
fn both_protocols_require_evidence_outside_the_model_text() {
    let offer = listing();
    let data = json!({"offers":[offer]});
    let expected = results(json!([offer]));
    assert_eq!(
        (
            expected[&(0, MidRange)].price,
            expected[&(0, MidRange)].url.as_str()
        ),
        (41.9, SOURCE)
    );
    let mut res = responses(&json!([offer]));
    res["output"][0]["status"] = json!("failed");
    assert_eq!(
        parse(&res, true, &market(), MidRange, &[product()], None).unwrap_err(),
        NO_SEARCH
    );
    res["output"][1]["content"][0]["annotations"] = json!([{"type":"url_citation","url":SOURCE}]);
    assert_eq!(
        parse(&res, true, &market(), MidRange, &[product()], None)
            .unwrap()
            .len(),
        1
    );
    res["status"] = json!("incomplete");
    assert!(parse(&res, true, &market(), MidRange, &[product()], None).is_err());
    let mut chat = json!({"choices":[{"finish_reason":"stop","message":{
        "content":format!("### Search\n```json\n{data}\n```"),
        "annotations":[{"type":"url_citation","url_citation":{"url":SOURCE}}]}}]});
    assert_eq!(
        parse(&chat, false, &market(), MidRange, &[product()], None).unwrap()[&(0, MidRange)]
            .supplier,
        "Atelier"
    );
    chat["choices"][0]["message"]["annotations"] = json!([]);
    assert_eq!(
        parse(&chat, false, &market(), MidRange, &[product()], None).unwrap_err(),
        NO_SEARCH
    );
    chat["citations"] = json!([SOURCE]);
    assert_eq!(
        parse(&chat, false, &market(), MidRange, &[product()], None)
            .unwrap()
            .len(),
        1
    );
    chat["choices"][0]["finish_reason"] = json!("length");
    assert!(parse(&chat, false, &market(), MidRange, &[product()], None).is_err());
}

#[test]
fn completed_search_without_hits_can_continue_but_cannot_supply_an_uncited_price() {
    let mut res = responses(&json!([]));
    res["output"][0]["action"]["sources"] = json!([]);
    assert!(
        parse(&res, true, &market(), MidRange, &[product()], None)
            .unwrap()
            .is_empty()
    );
    res["output"][1]["content"][0]["text"] = json!(json!({"offers":[listing()]}).to_string());
    assert_eq!(
        parse(&res, true, &market(), MidRange, &[product()], None).unwrap_err(),
        NO_SEARCH
    );
}

#[test]
fn mismatches_and_untrusted_fields_cannot_silently_change_a_price() {
    for (field, invalid) in [
        ("tier", json!(null)),
        ("tier", json!({"mid-range": null})),
        ("tier", json!("premium")),
        ("tier", json!("mid")),
        ("tier", json!("compare-all")),
        ("price", json!(-1)),
        ("price", json!(0)),
        ("price", json!(1e12)),
        ("price", json!("1,10")),
        ("currency", json!("€")),
        ("country", json!("CA")),
        ("unit", json!("pack")),
        ("id", json!(2)),
        ("id", json!(0)),
        ("id", json!(18446744073709551615u64)),
        ("title", json!("  ")),
        ("title", json!("line\nbreak")),
        ("supplier", json!("shop\u{202e}attack")),
        ("supplier", json!("x".repeat(129))),
        ("url", json!("https://shop.example/fr/products/oak?sku=72")),
        ("url", json!("https://evil.example/offer")),
    ] {
        let mut row = listing();
        row[field] = invalid;
        assert!(results(json!([row])).is_empty(), "{row}");
    }
    assert!(results(json!([listing(), listing()])).is_empty());
    assert_eq!(results(json!([{"id":2,"price":false},listing()])).len(), 1);
}

#[test]
fn evidence_must_point_to_a_direct_retail_page() {
    for url in [
        "file:///etc/hosts",
        "data:text/plain,buy",
        "javascript:alert(1)",
        "https://user@site.test/x",
        "https://127.0.0.1/x",
        "https://10.0.0.1/x",
        "https://[::1]/x",
        "https://server.local/x",
        "https://router.home.arpa/x",
        "https://router/x",
        "http://store.test/a",
        "https://shop.example:444/p",
        "http://127.0.0.1:8081/offer",
    ] {
        assert!(product_url(url, Some(8080)).is_none(), "{url}");
    }
    assert!(product_url("http://127.0.0.1:8080/offer", Some(8080)).is_some());
    assert_eq!(
        product_url(
            "https://shop.example/x?utm_source=openai&sku=red%2Fgreen&size=9",
            None
        )
        .unwrap(),
        "https://shop.example/x?sku=red%2Fgreen&size=9"
    );
}

#[test]
fn unsupported_profiles_and_invalid_markets_are_blocked_before_contact() {
    let mut p = Profile {
        tools: false,
        model: "shop".into(),
        ..Profile::default()
    };
    let stopped = std::sync::atomic::AtomicBool::new(false);
    assert_eq!(chat_search(&stopped, &p, &market()).unwrap_err(), NO_TOOLS);
    p.tools = true;
    for (country, city) in [("ZZ", "Paris"), ("", ""), ("fr", "Lyon"), ("FR", "A\nB")] {
        assert!(
            chat_search(
                &stopped,
                &p,
                &Market {
                    country: country.into(),
                    city: city.into()
                }
            )
            .is_err()
        );
    }
}

fn chat_search(
    stop: &std::sync::atomic::AtomicBool,
    profile: &Profile,
    market: &Market,
) -> Result<Listings> {
    crate::chat::run(
        stop,
        search(profile, None, market, MidRange, &[product()], None),
    )
}

#[test]
fn automatic_protocol_matches_hosted_search_without_overriding_explicit_choices() {
    let mut profile = Profile {
        model: "gpt-6-astra".into(),
        ..Profile::default()
    };
    assert!(responses_api(&profile));
    profile.model = "gpt-5-search-api".into();
    assert!(!responses_api(&profile));
    profile.api = Api::Responses;
    assert!(responses_api(&profile));
    profile.api = Api::Chat;
    assert!(!responses_api(&profile));
    profile.api = Api::Auto;
    profile.base_url = "https://other.example/v1".into();
    profile.model = "gpt-6-astra".into();
    assert!(!responses_api(&profile));
}

#[test]
fn providers_only_receive_the_requested_tiers_in_the_product_query() {
    assert_eq!(PriceRange::default(), MidRange);
    for api in [Api::Responses, Api::Chat] {
        let profile = Profile {
            api,
            ..Profile::default()
        };
        for (range, tiers) in [
            (EntryLevel, json!(["entry-level"])),
            (MidRange, json!(["mid-range"])),
            (Premium, json!(["premium"])),
            (CompareAll, json!(["entry-level", "mid-range", "premium"])),
        ] {
            let (_, body) = request(&profile, &market(), range, &[product(), product()]);
            let data = if api == Api::Chat {
                assert!(
                    body["web_search_options"]["user_location"]["approximate"]
                        .get("tiers")
                        .is_none()
                );
                &body["messages"][1]["content"]
            } else {
                assert!(body["tools"][0]["user_location"].get("tiers").is_none());
                assert_eq!(
                    body["max_tool_calls"],
                    if range == CompareAll { 14 } else { 6 }
                );
                &body["input"]
            };
            let query: Value = serde_json::from_str(data.as_str().unwrap()).unwrap();
            assert_eq!(query["tiers"], tiers);
            assert_eq!(query["products"].as_array().unwrap().len(), 2);
        }
    }
}

fn tiered(tier: PriceRange, price: f64, url: &str) -> Value {
    let mut offer = listing();
    offer["tier"] = json!(tier);
    offer["price"] = json!(price);
    offer["url"] = json!(url);
    offer
}

const BASIC: &str = "https://shop.example/fr/products/basic";
const DELUXE: &str = "https://shop.example/fr/products/deluxe";

fn compared(offers: Value) -> Listings {
    let mut reply = responses(&offers);
    reply["output"][0]["action"]["sources"] =
        json!([BASIC, SOURCE, DELUXE, format!("{SOURCE}#description")]);
    parse(&reply, true, &market(), CompareAll, &[product()], None).unwrap()
}

#[test]
fn comparisons_are_grouped_by_product_and_tier_and_allow_gaps() {
    let low = tiered(EntryLevel, 25., BASIC);
    let mid = listing();
    let high = tiered(Premium, 185., DELUXE);
    let found = compared(json!([high, low, mid]));
    assert_eq!(found.len(), 3);
    assert_eq!(found[&(0, EntryLevel)].url, BASIC);
    assert_eq!(found[&(0, MidRange)].price, 41.9);
    assert_eq!(found[&(0, Premium)].price, 185.);
    // The same listing can match another product, never two ranges of the same product.
    let mut second = mid.clone();
    second["id"] = json!(2);
    let reply = responses(&json!([mid, second]));
    assert_eq!(
        parse(
            &reply,
            true,
            &market(),
            CompareAll,
            &[product(), product()],
            None
        )
        .unwrap()
        .len(),
        2
    );
    let mut unknown = high.clone();
    unknown["tier"] = json!("compare-all");
    let mut missing = high.clone();
    missing.as_object_mut().unwrap().remove("tier");
    let mut uncited = high.clone();
    uncited["url"] = json!("https://unrelated.example/deluxe");
    for offers in [
        json!([low, mid]),
        json!([low, mid, high, high]),
        json!([low, mid, missing, unknown, uncited]),
    ] {
        let found = compared(offers);
        assert_eq!(found.len(), 2);
        assert!(!found.contains_key(&(0, Premium)));
    }
    // A one-tier search cannot substitute a different price range.
    for tier in PriceRange::TIERS {
        let mut reply = responses(&json!([low, mid, high]));
        reply["output"][0]["action"]["sources"] = json!([BASIC, SOURCE, DELUXE]);
        let only = parse(&reply, true, &market(), tier, &[product()], None).unwrap();
        assert_eq!(only.keys().copied().collect::<Vec<_>>(), [(0, tier)]);
    }
}

#[test]
fn conflicting_tiers_do_not_get_relabelled_or_suppress_unrelated_matches() {
    let low = tiered(EntryLevel, 25., BASIC);
    for high in [
        tiered(Premium, 180., &format!("{SOURCE}&utm_source=search")),
        tiered(Premium, 180., &format!("{SOURCE}#description")),
        tiered(Premium, 41.9, DELUXE),
        tiered(Premium, 36., DELUXE),
    ] {
        let found = compared(json!([low, high, listing()]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[&(0, EntryLevel)].price, 25.);
    }
    let mut high = tiered(Premium, 36., DELUXE);
    high["currency"] = json!("KWD");
    assert_eq!(compared(json!([listing(), high])).len(), 2);
}

use super::*;
use crate::chat::config::Api;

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
    json!({"id":1, "unit":"item", "title":"Chair, oak", "supplier":"Atelier", "country":"FR",
        "url":SOURCE, "price":41.9, "currency":"EUR"})
}

fn responses(offers: &Value) -> Value {
    json!({"status":"completed","output":[
        {"type":"web_search_call","status":"completed","action":{"type":"search","sources":[
            {"type":"url","url":format!("{SOURCE}&utm_source=openai")}]}},
        {"type":"message","role":"assistant","content":[
            {"type":"output_text","text":json!({"offers":offers}).to_string()}]}]})
}
fn results(offers: Value) -> BTreeMap<usize, Listing> {
    parse(&responses(&offers), true, &market(), &[product()], None).unwrap()
}

#[test]
fn web_search_requests_include_a_coarse_market_and_products_only() {
    for api in [Api::Responses, Api::Chat] {
        let p = Profile {
            api,
            model: "shop".into(),
            instructions: "secret preference".into(),
            ..Profile::default()
        };
        let (endpoint, body) = request(&p, &market(), &[product()]);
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
                "market":{"country":"FR","city":"Lyon"}, "products":[{"id":1,"product":{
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
        (expected[&0].price, expected[&0].url.as_str()),
        (41.9, SOURCE)
    );
    let mut res = responses(&json!([offer]));
    res["output"][0]["status"] = json!("failed");
    assert_eq!(
        parse(&res, true, &market(), &[product()], None).unwrap_err(),
        NO_SEARCH
    );
    res["output"][1]["content"][0]["annotations"] = json!([{"type":"url_citation","url":SOURCE}]);
    assert_eq!(
        parse(&res, true, &market(), &[product()], None)
            .unwrap()
            .len(),
        1
    );
    res["status"] = json!("incomplete");
    assert!(parse(&res, true, &market(), &[product()], None).is_err());
    let mut chat = json!({"choices":[{"finish_reason":"stop","message":{
        "content":format!("### Search\n```json\n{data}\n```"),
        "annotations":[{"type":"url_citation","url_citation":{"url":SOURCE}}]}}]});
    assert_eq!(
        parse(&chat, false, &market(), &[product()], None).unwrap()[&0].supplier,
        "Atelier"
    );
    chat["choices"][0]["message"]["annotations"] = json!([]);
    assert_eq!(
        parse(&chat, false, &market(), &[product()], None).unwrap_err(),
        NO_SEARCH
    );
    chat["citations"] = json!([SOURCE]);
    assert_eq!(
        parse(&chat, false, &market(), &[product()], None)
            .unwrap()
            .len(),
        1
    );
    chat["choices"][0]["finish_reason"] = json!("length");
    assert!(parse(&chat, false, &market(), &[product()], None).is_err());
}

#[test]
fn completed_search_without_hits_can_continue_but_cannot_supply_an_uncited_price() {
    let mut res = responses(&json!([]));
    res["output"][0]["action"]["sources"] = json!([]);
    assert!(
        parse(&res, true, &market(), &[product()], None)
            .unwrap()
            .is_empty()
    );
    res["output"][1]["content"][0]["text"] = json!(json!({"offers":[listing()]}).to_string());
    assert_eq!(
        parse(&res, true, &market(), &[product()], None).unwrap_err(),
        NO_SEARCH
    );
}

#[test]
fn mismatches_and_untrusted_fields_cannot_silently_change_a_price() {
    for (field, invalid) in [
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
) -> Result<BTreeMap<usize, Listing>> {
    crate::chat::run(stop, search(profile, None, market, &[product()], None))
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

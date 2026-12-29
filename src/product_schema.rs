//! Public commands carry their own reference. The Assistant may cite only
//! an integer ID issued by this turn's isolated search.
use serde_json::{Value, json};

pub fn sample_id() -> Value {
    json!({"type":"integer","minimum":1,"description":"From inspect_product_image or sample_material this turn. Applies the actual measured colour and texture. Omit color when using this."})
}
fn properties(chat: bool, vanity: bool) -> Value {
    let source = json!({"type":"string","maxLength":2048,"pattern":"^https://"});
    let name = json!({"type":"string","minLength":1,"maxLength":if vanity{120}else{160}});
    let provisional = json!({"type":"boolean","description":"True for a tentative match or assumed product dimensions."});
    let thickness = json!({"type":"number","minimum":0.01,"maximum":1000});
    let mut fields = json!({
        "finish":{"enum":home_model::Finish::ALL},
        "color":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}}
    });
    if chat {
        fields["product"] = name;
        fields["sample_id"] = sample_id();
        fields["color"]["description"] = json!(
            "RGB estimate only. To reuse a sampled product in the current preview, match its exact name, finish and decor and omit color and sample_id."
        );
        fields["source_id"] = json!({"type":"integer","minimum":1,"description":"Matching web_search source ID from this turn only. Omit for an unconfirmed product."});
        fields["provisional"] = provisional;
        if !vanity {
            fields["thickness_mm"] = thickness;
        }
    } else {
        let measurement = json!({"type":"object","properties":{
            "rgb":fields["color"],"source":source,"page":{"type":"integer","minimum":1,"maximum":1000},
            "label":{"type":"string","maxLength":100},"courses":{"type":"boolean"}
        },"required":["rgb"],"additionalProperties":false});
        fields["product"] = json!({"type":"object","properties":{"name":name,"source":source,
            "thickness_mm":thickness,"provisional":provisional,"sample":measurement},"required":["name"],"additionalProperties":false});
        fields["swatch"] = json!({"type":"string","minLength":65536,"maxLength":65536,"description":"Base64 of 128 × 128 raw RGB texels matching color and product.sample.rgb."});
        if !vanity {
            let detail = json!({"type":"object","properties":{"jpeg":{"type":"string","maxLength":65536}},
                "required":["jpeg"],"additionalProperties":false,"description":"Base64 JPEG of a square 256 or 512 px material patch."});
            fields["swatch"] = json!({"oneOf":[fields["swatch"],detail]});
        }
    }
    fields
}

fn size(n: usize, description: &str) -> Value {
    json!({"type":"array","items":{"type":"number","exclusiveMinimum":0},"minItems":n,"maxItems":n,"description":description})
}

pub fn covering(chat: bool) -> Value {
    let mut fields = properties(chat, false);
    fields["size_mm"] = size(
        2,
        "One plank (either order, long axis at angle) or tile [horizontal,vertical] in mm. For boards use oak. Omit for continuous finishes.",
    );
    fields["angle"] = json!({"type":"number","minimum":-360,"maximum":360,"description":"Clockwise grain or tile direction, 0 along +X."});
    fields["decor"] =
        json!({"type":"boolean","description":"Relief version of a tile. Omit for smooth."});
    if chat {
        fields["target"] = json!({"enum":["floor","walls","ceiling","item"]});
        fields["ids"] = json!({"type":"array","items":{"type":"integer","minimum":1},"minItems":1,"maxItems":128,
            "description":"Room IDs for floors/ceilings, furniture IDs for items. For walls use wall IDs or omit to cover all solid interior faces of room."});
        fields["room"] = json!({"type":"integer","minimum":1,"description":"Required for walls only. Room whose interior receives the finish."});
    }
    let required = if chat {
        ["product", "finish", "target"]
    } else {
        ["product", "finish", "color"]
    };
    json!({"type":"object","properties":fields,"required":required,"additionalProperties":false})
}

pub fn vanity(chat: bool) -> Value {
    let mut fields = properties(chat, true);
    fields["cabinet_mm"] = size(3, "Cabinet width, depth, body height without feet or top.");
    fields["top_mm"] = size(3, "Ceramic top width, depth, thickness including overhang.");
    fields["feet_mm"] = json!({"type":"number","minimum":0,"maximum":650});
    fields["panel_mm"] = json!({"type":"number","minimum":8,"maximum":30});
    fields["service_gap_mm"] = json!({"type":"number","minimum":0,"description":"Clear plumbing space at the back (vide sanitaire). Use the published figure when available."});
    fields["drawer_depth_mm"] = json!({"type":"number","minimum":80,"description":"Drawer box depth before the front. Omit to fit."});
    fields["drawer_front_mm"] = json!({"type":"number","exclusiveMinimum":0,"description":"Height of one full overlay drawer front. Read the front elevation. Omit for inset drawers."});
    fields["foot_width_mm"] = json!({"type":"number","minimum":10,"maximum":80,"description":"Square foot section, if specified."});
    fields["rear_lip"] = json!({"type":"boolean","description":"Small raised ceramic drip edge at the rear of the top."});
    fields["basins"] = json!({"type":"integer","minimum":1,"maximum":2});
    fields["bowl_mm"] = size(2, "Each bowl opening [width,depth]. Omit to fit.");
    fields["drawer_rows"] = json!({"type":"integer","minimum":1,"maximum":4});
    fields["drawer_columns"] = json!({"type":"integer","minimum":1,"maximum":3,"description":"Defaults to a single full-width bank, even for two basins."});
    let mut required = vec![
        "product",
        "finish",
        "cabinet_mm",
        "top_mm",
        "feet_mm",
        "basins",
        "drawer_rows",
    ];
    if !chat {
        required.push("color");
    }
    json!({"type":"object","properties":fields,"required":required,"additionalProperties":false})
}

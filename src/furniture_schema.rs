//! The chat tool and the replayable editor command share the geometry
//! vocabulary. Only chat can turn a region of its active image into texels.
use home_model::{Finish, furniture};
use serde_json::{Value, json};

fn vector(n: usize) -> Value {
    json!({"type":"array","minItems":n,"maxItems":n,"items":{"type":"number"}})
}
pub fn sample() -> Value {
    let fraction = json!({"type":"number","minimum":0,"maximum":1});
    json!({"description":"A clean texture patch, normalized 0 to 1 from image top left. Use [left,top,right,bottom] or four [x,y] corners clockwise from top left for perspective correction. Avoid edges, shadows, gaps and hardware.",
    "anyOf":[
        {"type":"array","minItems":4,"maxItems":4,"items":fraction},
        {"type":"array","minItems":4,"maxItems":4,"items":{"type":"array","minItems":2,"maxItems":2,"items":fraction}}
    ]})
}
pub fn materials(image: bool) -> Value {
    let ratio = json!({"type":"number","minimum":0,"maximum":1});
    let mut fields = json!({
        "name":{"type":"string"},
        "finish":{"type":"string","enum":Finish::ALL},
        "color":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
        "roughness":ratio,"metallic":ratio,"glass":{"type":"boolean"}
    });
    if image {
        fields["sample"] = sample();
    }
    json!({"type":"array","maxItems":furniture::MAX_MATERIALS,"items":{
        "type":"object","properties":fields,"required":["name"],"additionalProperties":false
    }})
}

pub fn parts(patch: bool) -> Value {
    let v = vector(3);
    let point = vector(2);
    let polygon = json!({"type":"array","minItems":3,"maxItems":512,"items":point});
    let length = json!({"type":"number","minimum":0});
    let required = if patch {
        json!(["name"])
    } else {
        json!(["name", "material", "shape"])
    };
    json!({"type":"array","maxItems":furniture::MAX_PARTS,"items":{
        "type":"object","properties":{
            "name":{"type":"string"},
            "material":{"type":"string","description":"Exact material name."},
            "shape":{"type":"string","enum":["box","panel","frame","drawer","cylinder","ellipsoid","beam","rod","mesh"]},
            "at":{"description":"Local minimum corner [right,front,up] mm from the rear left floor corner. For beam/rod use start point.","type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}},
            "size":{"description":"[width,depth,height] mm. Required except for beam, rod or mesh.","type":"array","minItems":3,"maxItems":3,"items":{"type":"number","exclusiveMinimum":0}},
            "end":{"description":"Beam/rod end point in same frame as at.","type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
            "rotate":{"description":"Degrees around right, front, up axes about part centre, applied in order. Positive yaw turns clockwise on plan.","type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},
            "count":{"type":"integer","minimum":1,"maximum":64,"description":"Number including original. Set step to the offset per copy."},"step":v,
            "radius":{"type":"number","minimum":0,"description":"Edge rounding for box, beam or frame."},
            "thickness":{"type":"number","exclusiveMinimum":0,"description":"Square bar width for open 4-post frame or beam, rod diameter or drawer wall thickness."},
            "rail_height":{"type":"number","minimum":0,"description":"Frame lower rail bottom above its feet. Top and lower rails on all four sides."},
            "extension":{"type":"number","minimum":0,"description":"Hollow drawer travel toward +front in mm from its closed at. Extends overall depth."},
            "body_height":{"type":"number","minimum":0,"description":"Drawer back and side height. Defaults to 72% of its front height."},
            "notch":{"type":"array","minItems":2,"maxItems":2,"items":length,"description":"[width,drop] mm of a centred curved cutout in top edge of panel or drawer front."},
            "top_scale":{"type":"number","minimum":0,"maximum":8,"description":"Vertical cylinder taper. 1 straight, 0 cone."},
            "outline":{"type":"array","minItems":3,"maxItems":512,"items":point,"description":"Panel or drawer front outline in local [right,up] mm inside size. Omit for a rectangle or notch."},
            "holes":{"type":"array","maxItems":16,"items":polygon,"description":"Through-cut polygons in local [right,up] mm, fully inside panel or drawer front."},
            "vertices":{"type":"array","maxItems":1024,"items":v,"description":"Free mesh vertex offsets from at in mm."},
            "triangles":{"type":"array","maxItems":2048,"items":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0}},"description":"Mesh indices, zero based, outward winding."},
            "uv":{"type":"array","maxItems":1024,"items":point,"description":"Optional mesh texture coordinates in [0,1] per vertex."},
            "vertical_grain":{"type":"boolean","description":"Rotate texture mapping by a quarter turn on this part."}
        },"required":required,"additionalProperties":false
    }})
}

pub fn design() -> Value {
    json!({"type":"object","properties":{
        "name":{"type":"string"},"materials":materials(false),"parts":parts(false)
    },"required":["name","materials","parts"],"additionalProperties":false})
}

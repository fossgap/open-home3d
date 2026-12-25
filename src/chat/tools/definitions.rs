use serde_json::{Value, json};

fn function(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{
        "name":name,"description":description,
        "parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}
    }})
}

pub fn schema(editable: bool, has_image: bool) -> Value {
    let id = json!({"type":"integer","minimum":1});
    let text = json!({"type":"string"});
    let page = json!({"type":"integer","minimum":0,"description":"Zero-based result offset for another page."});
    let limit = json!({"type":"integer","minimum":1,"maximum":32});
    let number = json!({"type":"number"});
    let point = json!({"type":"array","items":number,"minItems":2,"maxItems":2});
    let mut list = vec![
        function(
            "get_project",
            "Get a live summary, floor and room IDs, selected objects, furniture and pending review state. Measurements in millimetres. Reads include any staged changes. Use next_offset to page through rooms, items and selected IDs.",
            json!({"level":id,"offset":page}),
            &[],
        ),
        function(
            "inspect_objects",
            "Get geometry, finishes, prices and IDs. Filter by IDs, room, type or name. Defaults to active level.",
            json!({"level":id,"ids":{"type":"array","items":id,"maxItems":32},"room":id,"query":text,"offset":page,"limit":limit,
                "category":{"type":"string","enum":["furniture","room","wall","opening","note"]}}),
            &[],
        ),
        function(
            "inspect_furniture",
            "Read named components, materials and sizes of a piece created with build_furniture. Use its placed item id on the active floor, including a pending preview.",
            json!({"id":id,"offset":page,"limit":limit}),
            &["id"],
        ),
        function(
            "list_catalog",
            "Find furniture by name, category or kind. Use the exact returned kind to place it.",
            json!({"query":text,"offset":page,"limit":limit}),
            &[],
        ),
        function(
            "get_estimate",
            "Get costs, spending, remaining budget, areas and materials in the project's display currency. Individual price_eur fields in inspect_objects are always in EUR.",
            json!({"offset":page,"limit":limit}),
            &[],
        ),
    ];
    if has_image {
        list.push(function("sample_material","Measure RGB in a patch of the attached image. To use the actual texture pass the same sample directly on a build_furniture material.",
            json!({"sample":crate::furniture_schema::sample()}),&["sample"]));
    }
    if editable {
        // Keep the advertised schema small enough for local context windows.
        // Exact per-operation schemas come from the same source as MCP.
        let commands = crate::mcp::command_schema();
        let names = commands["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|choice| choice["properties"]["op"]["const"].clone())
            .filter(|op| op != "build_furniture")
            .collect::<Vec<_>>();
        let op = json!({"type":"string","enum":names});
        let replace = json!({"type":"boolean","description":"Replace the pending proposal and start from the real design. Defaults to false (append)."});
        list.push(function("build_furniture",
            "Construct custom 3D furniture from named materials and parts, or revise it by placed id. For a new piece give name, materials, parts and room for automatic placement (or exact plan centre at). For revisions give id and only changed fields keyed by name, or new parts. One piece is one editable placement. All sizes in mm. Component at is its rear-left-bottom corner, +right,+front,+up. Use distinct named drawers to vary extension.",
            json!({
                "id":id,"name":text,"room":id,"at":point,"angle":number,
                "direction":{"type":"string","enum":["north","south","east","west"],"description":"Preferred wall for automatic room placement."},
                "catalogue":{"type":"boolean","description":"Also keep a reusable copy. Defaults to true for new furniture, false for revisions of approved furniture."},
                "materials":crate::furniture_schema::materials(has_image),
                "parts":crate::furniture_schema::parts(true),
                "remove_parts":{"type":"array","items":text},"remove_materials":{"type":"array","items":text},
                "replace":replace
            }),&[]));
        list.push(function("create_apartment","Create a complete apartment on an empty level in one call. Includes an open kitchen/living room, bedrooms, bathroom, separate WC, hall, doors, windows, storage and furniture. T2/T3/T4/T5 have 1/2/3/4 bedrooms. Use draw_plan instead for reference drawings.",
            json!({
                "bedrooms":{"type":"integer","minimum":1,"maximum":4},
                "area_m2":{"type":"number","description":"Optional total usable area in m². Defaults to 52.5, 65, 77.5 or 90 respectively."},
                "furnished":{"type":"boolean","description":"Defaults to true."},
                "names":{"type":"array","items":text,"description":"Localized names in this order: living/kitchen, one per bedroom, bathroom, WC, hall."},
                "replace":replace
            }),&["bedrooms"]));
        list.push(function("draw_plan","Draw a custom floor plan on an empty level using millimetres. Rooms are nonoverlapping rectangles with opposite corners a and b on wall centre lines. Reuse identical coordinates on shared walls. Each opening's at is its centre on an exact wall line. For visible door swings, give hinge at the pivot end of the opening and toward anywhere inside the room the door swings into.",
            json!({
                "rooms":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","properties":{
                    "name":text,"a":point,"b":point
                },"required":["name","a","b"],"additionalProperties":false}},
                "openings":{"type":"array","maxItems":128,"items":{"type":"object","properties":{
                    "kind":{"type":"string","enum":["door","window","passage"]},"at":point,"width":number,"toward":point,"hinge":point
                },"required":["kind","at","width"],"additionalProperties":false}},
                "replace":replace
            }),&["rooms"]));
        if has_image {
            list.push(function("trace_plan","Trace wall lines and opening symbols in the supplied image on an empty level. Pass the real width of the entire image in mm including any margins. Best for clean drawings without text. Check the result against the image. Redraw with draw_plan and replace=true if necessary.",
                json!({"width_mm":{"type":"number","minimum":10,"maximum":1000000},"orthogonal":{"type":"boolean"},"replace":replace}), &["width_mm"]));
        }
        list.push(function("describe_edit" ,"Get the exact required fields and allowed values for a command before using it. Especially useful for fittings, materials, walls and construction.",json!({"op":op}),&["op"]));
        list.push(function("plan_layout","Stage a collision-checked layout on the active floor. place needs a catalogue kind. kitchen aligns cabinets to direction and can add an island. furnish needs a room purpose. style changes finishes. Use this instead of guessing placement coordinates.",
            json!({
                "task":{"type":"string","enum":["place","kitchen","furnish","style"]},"room":id,
                "kind":text,"support":id,"direction":{"type":"string","enum":["north","south","east","west"]},
                "island":{"type":"boolean"},"purpose":{"type":"string","enum":["living","bedroom","dining","office","bathroom","kitchen"]},
                "existing_only":{"type":"boolean"},"colors_only":{"type":"boolean"},
                "style":{"type":"string","enum":home_model::assistant::Style::ALL.map(|s|s.label())},
                "variant":{"type":"integer","minimum":1,"maximum":5},"replace":replace
            }),&["task","room"]));
        let fields = json!({
            "op":op,"id":id,"wall":id,"kind":text,"name":text,"text":text,"settings":{"type":"object"},
            "a":point,"b":point,"clear":point,"at":point,"delta":point,"end":point,"degrees":number,"angle":number,"width":number,"depth":number,"height":number,
            "thickness":number,"sill":number,"offset":number,"flip":{"type":"boolean"},"finishes":{"type":"boolean"},
            "elevation":{"type":"number","minimum":0,"maximum":50000,"description":"For place, set the furniture base above the floor in mm. Omit for automatic placement."},
            "color":{"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3},
            "part":{"anyOf":[{"type":"string"},{"type":"object","properties":{"room":id},"required":["room"],"additionalProperties":false}]},"finish":text,"side":text,
            "openings":{"type":"array","items":{"type":"object"}},"points":{"type":"array","items":point}
        });
        list.push(function("propose_edits","Stage ordered edits together for approval on the active floor. Use op, e.g. move(id,delta:[dx,dy]), rotate(id,degrees), paint(id,color:[r,g,b]), place(kind,at:[x,y],angle), rename(id,name) or add_measured_room(a:[x,y],clear:[width,depth]). Use describe_edit for exact fields. Deletes require an explicit request. Nothing is applied automatically.",
            json!({"replace":replace,"commands":{"type":"array","minItems":1,"maxItems":512,"items":{
                "type":"object","required":["op"],"properties":fields
            }}}),&["commands"]));
    }
    Value::Array(list)
}

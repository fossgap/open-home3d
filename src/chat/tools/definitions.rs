use serde_json::{Value, json};

fn function(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{
        "name":name,"description":description,
        "parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}
    }})
}

pub(in crate::chat) fn web_search() -> Value {
    function(
        "web_search",
        "Look up current public facts on the web with source IDs for inline citations. Use up to four concise, distinct queries per turn. Exclude private information and project records.",
        json!({"query":{"type":"string","minLength":1,"maxLength":400},
            "material_images":{"type":"boolean","description":"For product finishes, locate direct high-resolution grain, colour or tile images as well as specifications."}}),
        &["query"],
    )
}

pub(in crate::chat) fn read_product_sheet() -> Value {
    function(
        "read_product_sheet",
        "Inspect diagrams and dimensions in a public technical PDF cited by web_search this turn. Pass only its source ID. Counts toward the four web lookups.",
        json!({"source_id":{"type":"integer","minimum":1}}),
        &["source_id"],
    )
}

pub(in crate::chat) fn inspect_product_image() -> Value {
    function(
        "inspect_product_image",
        "Use vision to locate material samples in a cited flat image, product page or catalogue PDF. Returns sample IDs, labels and measured RGB. Prefer a direct manufacturer texture or the page with a colour chart. Up to six vision requests per turn. If image_candidates are returned, inspect the matching source IDs next.",
        json!({"source_id":{"type":"integer","minimum":1},"page":{"type":"integer","minimum":1,"maximum":1000,"description":"One-based PDF page containing the swatches. Defaults to 1."}}),
        &["source_id"],
    )
}

pub fn schema(editable: bool, has_image: bool) -> Vec<Value> {
    let id = json!({"type":"integer","minimum":1});
    let image = json!({"type":"integer","minimum":1,"maximum":crate::chat::MAX_IMAGES,"description":"One-based reference image number. Defaults to 1."});
    let text = json!({"type":"string"});
    let page = json!({"type":"integer","minimum":0,"description":"Zero-based result offset for another page."});
    let limit = json!({"type":"integer","minimum":1,"maximum":32});
    let number = json!({"type":"number"});
    let point = json!({"type":"array","items":number,"minItems":2,"maxItems":2});
    let frame = json!({"type":"object","description":"Omit for world mm. Calibrate pixels with a printed span. origin is the pixel mapping to offset mm (default world [0,0]). Dimensions stay in mm.",
        "properties":{"image":image,"origin":point,"offset":point,"mm_per_pixel":number,"y_mm_per_pixel":number,"degrees":number},
        "required":["image","origin","mm_per_pixel"],"additionalProperties":false});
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
    let mut review = json!({"axes":{"type":"boolean","description":"Include wall endpoints and thicknesses."},
        "checks_only":{"type":"boolean","description":"For repeat checks, keep measurements, IDs with problems, counts, visit, terrace and sheet checks. Omit large inventories and pixel tables."}});
    if has_image {
        review["frame"] = frame.clone();
    }
    list.push(function("review_drawing",
        "Verify the current level or its staged preview. Read areas, dimensions, legends, room connections, door swings and collisions, approximate 3D visitor routes, terrace edges, fixtures, mounting heights and service routes. Ceiling gaps are positive below the mounting surface, negative above and null without a ceiling. A null visitor means no route test was possible. With an attached sheet, include frame to project corners, pivots, open tips and fixtures onto its pixels and flag possible mismatches with door angles, hinge jambs, repeated ceiling symbols and nearby parallel rows of dashes. For route bends, read sheet_pixels.route_id_path with checks_only:false. For truncated lists use inspect_objects.",
        review, &[]));
    if has_image {
        list.push(function("inspect_sheet","Inspect one plan in original attachment pixels. Lines returns horizontal and vertical ink runs for locating wall axes and measuring scale. Colors returns colored symbol and text clusters for a technical sheet. Detail shows a magnified crop for reading small print. Only for detail, optionally supply the matching frame to overlay the model geometry on the image for comparison.",
            json!({"image":image,"region":{"type":"array","description":"Optional crop [left,top,right,bottom] in pixels.","items":{"type":"integer","minimum":0},"minItems":4,"maxItems":4},"mode":{"type":"string","enum":["lines","colors","detail"]},"frame":frame,"overlay":{"type":"string","enum":["architecture","fixtures","services"]},"minimum":{"type":"integer","minimum":1,"description":"Minimum run length (at least 8 px) or colored pixel count."}}), &["image"]));
        list.push(function("sample_material","Measure a clean patch of the attached image. Use the returned sample_id with apply_finishes, fit_vanity or build_furniture to use its colour and actual texture.",
            json!({"image":image,"sample":crate::furniture_schema::sample(),
                "vertical":{"type":"boolean","description":"Vertical grain in a rectangular sample."},
                "rows":{"type":"integer","minimum":2,"maximum":24,"description":"For a flat rectangular image of installed planks only, number of visible parallel courses."},
                "across":{"type":"number","minimum":1,"maximum":12,"description":"Approximate board lengths along each of those courses."}}),&["sample"]));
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
            .filter(|op| op != "build_furniture" && op != "cover" && op != "fit_vanity")
            .collect::<Vec<_>>();
        let op = json!({"type":"string","enum":names});
        let replace = json!({"type":"boolean","description":"Replace the pending proposal and start from the real design. Defaults to false (append)."});
        list.push(function("apply_finishes",
            "Stage named products and measured finishes. Group identical floors together. For walls give room and optionally wall ids. A specific wall overrides the room-wide base in the same call. Keep separate smooth and decorative products. Use sample_id to match each material, color only as a fallback.",
            json!({"finishes":{"type":"array","minItems":1,"maxItems":64,"items":crate::product_schema::covering(true)},"replace":replace}),
            &["finishes"]));
        let mut vanity = crate::product_schema::vanity(true);
        vanity["properties"]["id"] = id.clone();
        vanity["properties"]["replace"] = replace.clone();
        let mut required = vanity["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect::<Vec<_>>();
        required.push("id");
        list.push(function("fit_vanity",
            "Refit an existing basin in place. Use sample_id for the cabinet finish. Keeps ID, rear edge, angle and connections. Editable drawers, feet, pulls, inset basins and taps. Include the exact model, finish and all documented dimensions including the plumbing space. Use the manufacturer technical sheet as source_id if available. For a new fixture first place basin or twin-basin.",
            vanity["properties"].clone(),&required));
        let mut materials = crate::furniture_schema::materials(has_image);
        materials["items"]["properties"]["sample_id"] = crate::product_schema::sample_id();
        list.push(function("build_furniture",
            "Construct custom 3D furniture from named materials and parts, or revise it by placed id. For a new piece give name, materials, parts and room for automatic placement (or exact plan centre at). For revisions give id and only changed fields keyed by name, or new parts. One piece is one editable placement. All sizes in mm. Component at is its rear-left-bottom corner, +right,+front,+up. Use distinct named drawers to vary extension.",
            json!({
                "image":image,"id":id,"name":text,"room":id,"at":point,"angle":number,
                "direction":{"type":"string","enum":["north","south","east","west"],"description":"Preferred wall for automatic room placement."},
                "catalogue":{"type":"boolean","description":"Also keep a reusable copy. Defaults to true for new furniture, false for revisions of approved furniture."},
                "materials":materials,
                "parts":crate::furniture_schema::parts(true),
                "remove_parts":{"type":"array","items":text},"remove_materials":{"type":"array","items":text},
                "replace":replace
            }),&[]));
        list.push(function("create_apartment","Create a complete apartment on an empty level in one call. Includes an open kitchen/living room, bedrooms, bathroom, separate WC, hall, doors, windows, storage and furniture. T2/T3/T4/T5 have 1/2/3/4 bedrooms. Use draw_measured_plan for reference drawings.",
            json!({
                "bedrooms":{"type":"integer","minimum":1,"maximum":4},
                "area_m2":{"type":"number","description":"Optional total usable area in m². Defaults to 52.5, 65, 77.5 or 90 respectively."},
                "furnished":{"type":"boolean","description":"Defaults to true."},
                "names":{"type":"array","items":text,"description":"Localized names in this order: living/kitchen, one per bedroom, bathroom, WC, hall."},
                "replace":replace
            }),&["bedrooms"]));
        let path = json!({"type":"array","items":point,"minItems":2,"maxItems":97});
        let color = json!({"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3});
        let joinery = commands["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["properties"]["op"]["const"] == "fit")
            .unwrap()["properties"]["settings"]
            .clone();
        list.push(function("draw_measured_plan","Build an irregular floor from shared wall axes on a blank level. Positions in mm or original pixels via frame. List each wall ONCE, including full lengths through doors. Each path is consecutive points, repeat first to close. Use exact shared coordinates and join T junctions. open:true marks a room boundary with NO solid wall (e.g. entrance to living). Label every enclosed region, including floorless shafts (shaft:true), excluding terraces. Fit printed areas and dimensions to inside faces. Width/depth are full extents. Supply spans for dimension lines. Opening at = centre near axis, hinge = pivot end, toward = point on swing side. Windows take sash, fixed_lower mm and shutter. Style and glazed are for doors.",
            json!({"frame":frame,"project":text,"level_name":text,"ceiling_mm":{"type":"number","minimum":10,"maximum":50000,"description":"Set the ceiling and ordinary wall heights only when the floor-to-ceiling height is given. Omit if unknown."},"north":{"type":"number","description":"Degrees clockwise from up."},
                "walls":{"type":"array","items":{"type":"object","properties":{"points":path,"thickness":number,"thickness_tolerance":{"type":"number","minimum":0,"maximum":100,"description":"Override global tolerance, 0 to fix this thickness."},"open":{"type":"boolean"}},"required":["points"],"additionalProperties":false}},
                "rooms":{"type":"array","items":{"type":"object","properties":{"name":text,"at":point,"shaft":{"type":"boolean","description":"An enclosed service void with no usable floor."},"area_m2":number,"width":number,"depth":number,"tile_mm":point,"finish":{"type":"string","enum":["oak","tile","stone","concrete","parquet","matte"]},"color":color},"required":["name","at"],"additionalProperties":false}},
                "show_dimensions":{"type":"boolean","description":"Display the measured spans as editable dimensions on the drawing."},
                "spans":{"type":"array","items":{"type":"object","properties":{"at":point,"axis":{"type":"string","enum":["x","y"]},"mm":number,"extent":{"type":"boolean","description":"True for overall projected width or depth to extreme corners. Otherwise measure inside the room through at."}},"required":["at","axis","mm"],"additionalProperties":false}},
                "openings":{"type":"array","items":{"type":"object","properties":{"kind":{"type":"string","enum":["door","window","passage"]},"at":point,"width":number,"height":number,"sill":number,"hinge":point,"toward":point,"settings":joinery},"required":["kind","at","width"],"additionalProperties":false}},
                "snap":{"type":"number","description":"Merge near-identical X/Y axes within mm, defaults to 36 for pixels, 1 for mm."},
                "thickness_tolerance":{"type":"number","minimum":0,"maximum":100,"description":"For estimated wall thicknesses, allow up to this many mm change per wall path to reconcile rounded dimensions and areas. Omit for fixed thicknesses."},
                "max_shift":{"type":"number","minimum":0,"maximum":400,"description":"Max fitting adjustment per axis in mm, default 200, zero to keep geometry."},"replace":replace}),&["walls","rooms"]));
        list.push(function("adjust_openings","Change existing doors or windows by ID without redrawing the shell. Use at to move the centre along its existing wall. Width, height and sill are in mm. Omitted values are preserved. Supply a hinge point at the pivot jamb or toward on the opening side using the same frame as the drawing. Settings only change specified fields. Keep other settings. Use open percentage on doors only. To add a NEW fitted cupboard door within a room without splitting its floor, supply fronts. Set a and b at the frame ends, toward on the opening side, and height in mm. Default hinge at a, right=true at b. Resizing the height of an existing full-height fitted front also resizes its supporting frame. Optional opening width in mm leaves a stationary strip at the other end.",
            json!({"frame":frame,"openings":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","properties":{
                "id":id,"at":point,"width":number,"height":number,"sill":number,"hinge":point,"toward":point,"settings":joinery
            },"required":["id"],"additionalProperties":false}},
            "fronts":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","properties":{
                "a":point,"b":point,"toward":point,"width":number,"height":number,"thickness":number,"settings":joinery
            },"required":["a","b","toward","height"],"additionalProperties":false}}}),&[]));
        let room_ref = json!({"description":"Exact room name or ID.","anyOf":[id,text]});
        list.push(function("install_fixtures","Place or revise up to 48 items as one batch. Use kind to add or id to refit a fixture without losing its attachments. Use id for corrections after review. Supply at for new items unless centering on front_of. Omit at with an existing id to preserve its exact position. Use a frame for symbol centres in pixels. All sizes and mounting heights in mm. Wall is the side the BACK touches (north = top of sheet), or nearest, or wall ID. Specify room when snapping. Without wall, at is the exact centre and angle clockwise from facing down. adjust is the allowed clearance correction, default 160 mm in image mode and 0 in model mm. Nothing is staged if any item fails. For technical symbols use actual centre heights.",
            json!({"frame":frame,"room":room_ref,"items":{"type":"array","minItems":1,"maxItems":48,"items":{"type":"object","properties":{
                "id":id,"kind":{"type":"string","description":"Catalogue key, e.g. sink, dishwasher, stove, counter, fridge, washer, toilet, wall-toilet, shower, rain-shower, twin-basin, towel-rail, soffit, drop-beam (downstand below ceiling), chase, radiator, panel-cabinet, breaker, outlet, outlet-strip, data-outlet, cable-outlet, hob-outlet (32 A), shutter-feed (VR power), switch, dcl (ceiling light point), wall-light-point, thermostat, doorbell, smoke-alarm, tap, downpipe, drain, curb."},
                "name":text,"at":point,"room":room_ref,"wall":{"anyOf":[id,{"type":"string","enum":["north","south","west","east","nearest"]}]},
                "size":{"type":"array","items":number,"minItems":3,"maxItems":3,"description":"[width,depth,height] in local axes, optional."},
                "span_room":{"type":"boolean","description":"For a drop-beam or soffit on a flat ceiling, fit its length to both room edges. Specify room, at inside the strip, wall side or angle along the beam and size [nominal length overridden by span, projection from wall, drop] in mm. One per room. Omit adjust."},
                "front_of":{"type":"integer","minimum":1,"description":"Electrical cabinet or chase ID. Snap a control to its front at the lateral location of at, default centre for a new control. Use adjust for lateral clearance. Omit wall and angle. Positions are independent after placement."},
                "ceiling":{"type":"boolean","description":"Fit to the ceiling or underside of a soffit or beam at this point. Use id and ceiling:true for height-only corrections. Automatic for new overhead fixtures without stated heights. Incompatible with wall and explicit heights."},
                "elevation":{"type":"number","description":"Bottom above floor. Omit for standard mounting."},"center_height":number,"angle":number,"gap":number,"adjust":number,"color":color,"finish":text
                },"additionalProperties":false}}}),&["items"]));
        let pin = json!({"anyOf":[id,point],"description":"Installed fixture ID (follows it), or exact drawing point."});
        list.push(function("draw_connections","Draw the dashed connections shown on a technical plan. For clearly visible but unidentified lines, use system=reference and the original RGB color to trace solid lines without assuming a circuit or a pipe. Prefer fixture IDs for endpoints and give any intermediate bends as via. Follow the actual visible runs only, no speculative wiring. To change only the bends of an existing line use reroute with its note ID. Keep even short returns if visible. Heights belong on the fixtures. Use keynotes (short code and full description) to mark ambiguous symbols directly on a technical overlay without long labels.",
            json!({"frame":frame,
            "keynotes":{"type":"array","items":{"type":"object","properties":{"at":point,"code":{"type":"string","maxLength":6},"text":{"type":"string","maxLength":160},"color":color},"required":["at","code","text"],"additionalProperties":false}},
            "reroute":{"type":"array","description":"Replace all bends by line ID, retaining endpoints, pins, style and label. Exclude both endpoints. Use via:[] for a straight line.","maxItems":64,"items":{"type":"object","properties":{"id":id,"via":{"type":"array","items":point,"maxItems":32}},"required":["id","via"],"additionalProperties":false}},
            "routes":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","properties":{
                "name":text,"system":{"enum":["lighting","power","data","water","drainage","heating","reference"]},"color":color,
                "from":pin,"to":pin,"via":{"type":"array","items":point,"maxItems":32}
            },"required":["name","system","from","to"],"additionalProperties":false}}}),&[]));
        list.push(function("correct_drawing","Revise the latest draw_measured_plan, adjust_openings, draw_outdoor, install_fixtures or draw_connections batch before another edit. Correct failures or replace just that batch without duplicating it. Paths start at / and use zero-based array indices. Set e.g. /items/2/at, /walls/3/points/0, /openings/1/settings. Use /items/- to append. Omit value to remove. Applies all corrections together and reruns the original checks.",
            json!({"changes":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"object","properties":{"path":text,"value":{}},"required":["path"],"additionalProperties":false}}}),&["changes"]));
        let edge = json!({"type":"integer","minimum":0});
        let edge_list = json!({"type":"array","items":edge});
        list.push(function("draw_outdoor","Append a separately measured terrace, patio or balcony. Use the actual polygon including angled edges. Edge 0 joins point 0 to 1, last edge closes to point 0. Supply lengths of printed edges in mm and area_m2 for fitting. Set align_edge to the side against a straight facade to align both ends, preserving fitted lengths and area. An unaligned side can leave a gap even if the visitor check passes. List exposed edges for rails or privacy screens. Heights in mm. Never overlap indoor space.",
            json!({"frame":frame,"name":text,"points":path,"area_m2":number,"align_edge":edge,"show_dimensions":{"type":"boolean"},
                "lengths":{"type":"array","items":{"type":"object","properties":{"edge":edge,"mm":number},"required":["edge","mm"],"additionalProperties":false}},
                "rails":edge_list,"screens":edge_list,"tile_mm":{"type":"array","items":number,"minItems":2,"maxItems":2,"description":"Individual tile width and depth in mm."},"rail_height":number,"screen_height":number,
                "finish":{"enum":["tile","concrete","stone","oak"]},"color":color,"max_shift":number,"snap":number}),
                &["name","points"]));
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
            list.push(function("trace_plan","Trace wall lines and opening symbols in the supplied image on an empty level. Pass the real width of the entire image in mm including any margins. Best for clean drawings without text. Check the result against the image. Redraw with draw_measured_plan and replace=true if necessary.",
                json!({"image":image,"width_mm":{"type":"number","minimum":10,"maximum":1000000},"orthogonal":{"type":"boolean"},"replace":replace}), &["width_mm"]));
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
        let mut fields = json!({
            "op":op,"id":id,"wall":id,"visible":{"type":"boolean"},"outdoor":{"type":"boolean"},"project":text,"level_name":text,"north":number,"kind":text,"name":text,"text":text,"settings":{"type":"object"},
            "a":point,"b":point,"clear":point,"at":point,"delta":point,"end":point,"degrees":number,"angle":number,"width":number,"depth":number,"height":number,
            "thickness":number,"sill":number,"offset":number,"flip":{"type":"boolean"},"finishes":{"type":"boolean"},
            "elevation":{"type":"number","minimum":0,"maximum":50000,"description":"For place, set the furniture base above the floor in mm. Omit for automatic placement."},
            "color":{"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3},
            "part":{"anyOf":[{"type":"string"},{"type":"object","properties":{"room":id},"required":["room"],"additionalProperties":false}]},"finish":text,"side":text,
            "openings":{"type":"array","items":{"type":"object"}},"points":{"type":"array","items":point}
        });
        fields["align_walls"] = json!({"type":"boolean"});
        fields["settings"] = json!({"type":"object"});
        fields["size"] = point.clone();
        fields["code"] = text.clone();
        fields["from"] = id.clone();
        fields["to"] = id;
        fields["system"] = text;
        fields["style"] = json!({"type":"object"});
        list.push(function("propose_edits","Stage ordered edits together for approval on the active floor. Use op, e.g. move(id,delta:[dx,dy]), rotate(id,degrees), paint(id,color:[r,g,b]), place(kind,at:[x,y],angle), rename(id,name) or add_measured_room(a:[x,y],clear:[width,depth]). Use describe_edit for exact fields. Deletes require an explicit request. Nothing is applied automatically.",
            json!({"replace":replace,"commands":{"type":"array","minItems":1,"maxItems":512,"items":{
                "type":"object","required":["op"],"properties":fields
            }}}),&["commands"]));
    }
    list
}

//! Opt-in exercise against a user-specified endpoint and a generated home.
//! No calls on ordinary test runs (including an unconfigured --ignored).
use super::*;

fn test_profile() -> Profile {
    Profile {
        name: "Live test".into(),
        base_url: std::env::var("OH3D_AI_BASE_URL").expect("Specify the test server"),
        model: std::env::var("OH3D_AI_MODEL").expect("Specify a model with tool calling"),
        auth: if std::env::var_os("OH3D_AI_API_KEY").is_some() {
            config::Auth::Environment
        } else {
            config::Auth::None
        },
        ..Default::default()
    }
}

#[test]
#[ignore = "requires an explicitly configured provider, may use billable tokens"]
fn live_provider_revision() {
    if std::env::var("OH3D_TEST_PROVIDER").as_deref() != Ok("1") {
        return;
    }
    let profile = test_profile();
    let project = Project::example();
    let level = &project.levels[0];
    let room = level.rooms.iter().find(|r| r.name == "Bedroom").unwrap().id;
    let stop = AtomicBool::new(false);
    let send = |question: &str, history: &[Exchange], pending: &[Command]| {
        let request = Request {
            profile: &profile,
            key: None,
            project: &project,
            level: 0,
            selection: &[],
            history,
            question,
            images: &[],
            web_search: false,
            live_preview: false,
            pending,
            read_only: false,
            language: "English",
        };
        let mut streamed = String::new();
        let reply = ask(request, &stop, |event| match event {
            Progress::Preview(_) | Progress::Searching => unreachable!(),
            Progress::BeginReply => streamed.clear(),
            Progress::Text(piece) => streamed.push_str(&piece),
            Progress::Tool { name, error } => println!("Tool {name} accepted {}", error.is_none()),
        })
        .expect("Provider chat");
        assert!(!reply.text.trim().is_empty() && streamed == reply.text);
        println!(
            "{} tool calls, {} characters of summary",
            reply.calls,
            reply.text.chars().count()
        );
        (reply.text, reply.draft.expect("Missing preview").ready)
    };
    let first = "Using the project tools, rename the bedroom to Quiet studio and place one potted palm inside it. Keep all existing furniture. Stage both changes for review and summarize in one sentence.";
    let (answer, draft) = send(first, &[], &[]);
    let verify = |draft: &Project, name: &str| {
        let changed = &draft.levels[0];
        let r = changed.room(room).unwrap();
        assert_eq!(r.name, name);
        assert_eq!(changed.items.len(), level.items.len() + 1);
        assert!(level.items.iter().all(|i| changed.item(i.id) == Some(i)));
        assert!(
            changed
                .items
                .iter()
                .any(|i| level.item(i.id).is_none() && i.kind == "plant" && r.contains(i.pos))
        );
        assert_eq!(changed.walls, level.walls);
        assert_eq!(changed.notes, level.notes);
    };
    verify(&draft.draft, "Quiet studio");
    let history = [Exchange {
        images: vec![],
        question: first.into(),
        answer,
        outcome: "Preview awaiting approval.".into(),
    }];
    let (_, revised) = send(
        "Keep the pending palm exactly where you put it. Just change the proposed room name to Reading room instead. Summarize in one sentence.",
        &history,
        &draft.commands,
    );
    verify(&revised.draft, "Reading room");
    assert_eq!(draft.draft.levels[0].items, revised.draft.levels[0].items);
    assert_eq!(level.room(room).unwrap().name, "Bedroom");
    let mut editor = History::new(project.clone());
    editor.commit("Approve", revised.draft).unwrap();
    verify(editor.project(), "Reading room");
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
}

fn reference() -> Attachment {
    // At 10 mm/px, the wall axes span 7.24 × 3.12 m. The reference has a
    // wider room to the left, a doorway in the partition and a south entry.
    let pixels = image::RgbaImage::from_fn(800, 400, |x, y| {
        let vertical = (38..=362).contains(&y)
            && (x.abs_diff(38) <= 6
                || x.abs_diff(762) <= 6
                || (x.abs_diff(450) <= 6 && !(158..242).contains(&y)));
        let horizontal = (32..=768).contains(&x)
            && (y.abs_diff(44) <= 6 || (y.abs_diff(356) <= 6 && !(103..195).contains(&x)));
        if vertical || horizontal {
            image::Rgba([15, 23, 26, 255])
        } else {
            image::Rgba([255; 4])
        }
    });
    Attachment::decode(&exchange::png(&pixels).unwrap()).unwrap()
}

#[test]
fn tracing_only_exposes_checked_geometry() {
    let source = reference();
    let commands = source.trace(8000., true).unwrap();
    let home = Project::blank();
    let ready = assistant::checked_preview(&home, 0, commands, &AtomicBool::new(false)).unwrap();
    let l = &ready.draft.levels[0];
    assert_eq!(l.rooms.len(), 2);
    assert!(l.blueprint.is_none() && ready.draft.assets.is_empty());
    assert!(home.levels[0].walls.is_empty());
}

#[test]
#[ignore = "requires an explicitly configured provider, may use billable tokens"]
fn live_provider_floor_plan() {
    if std::env::var("OH3D_TEST_PROVIDER").as_deref() != Ok("1") {
        return;
    }
    let profile = test_profile();
    let home = Project::blank();
    let history = [Exchange {
        images:vec![],
        question:"Creer un T3 complètement aménagé".into(),
        answer:"Le projet est vide. Quelle surface souhaitez-vous pour votre T3 ? Je vous propose environ 65 m², avec un séjour-cuisine, deux chambres, une salle de bains, un WC séparé et des rangements, entièrement meublés. Je pars sur cette base ?".into(),
        outcome:"Answer only. No changes were made by this turn.".into(),
    }];
    let mut frames = vec![];
    let result = ask(
        Request {
            profile: &profile,
            key: None,
            project: &home,
            level: 0,
            selection: &[],
            history: &history,
            question: "Oui",
            images: &[],
            web_search: false,
            live_preview: true,
            pending: &[],
            read_only: false,
            language: "French",
        },
        &AtomicBool::new(false),
        |event| match event {
            Progress::Preview(frame) => frames.push(frame.edits),
            Progress::Tool { name, error } => println!("Tool {name} accepted {}", error.is_none()),
            _ => (),
        },
    )
    .expect("Apartment provider chat");
    println!(
        "Apartment: {} calls, {} tokens, preview stages {frames:?}",
        result.calls, result.tokens
    );
    assert!(!result.incomplete);
    let ready = result.draft.expect("Missing furnished preview").ready;
    let floor = &ready.draft.levels[0];
    println!(
        "Apartment: {} rooms, {:.2} m², {} items",
        floor.rooms.len(),
        floor.area(),
        floor.items.len()
    );
    assert_eq!(frames.last(), Some(&ready.commands.len()));
    assert!(floor.rooms.len() >= 5 && (floor.area() - 65.).abs() < 2.);
    assert!(floor.items.len() >= 20 && floor.items.iter().filter(|i| i.kind == "bed").count() == 2);
    assert!(home.levels[0].walls.is_empty());
}

#[test]
#[ignore = "requires a vision provider, may use billable tokens"]
fn live_provider_image_plan() {
    if std::env::var("OH3D_TEST_VISION").as_deref() != Ok("1") {
        return;
    }
    let profile = test_profile();
    let home = Project::blank();
    let image = reference();
    let result=ask(Request{
        profile:&profile,key:None,project:&home,level:0,selection:&[],history:&[],
        question:"Build the following plan from the attached drawing. Scale is 10 mm per pixel, including the margins. Use the visible wall positions and gaps. Leave it unfurnished.",
        images:std::slice::from_ref(&image),web_search:false,live_preview:true,pending:&[],read_only:false,language:"English"
    },&AtomicBool::new(false),|event| match event {
        Progress::Preview(frame)=>println!("Image preview: {} edits",frame.edits),
        Progress::Tool{name,error}=>println!("Tool {name} accepted {}",error.is_none()),
        _=>()
    }).expect("Vision provider chat");
    assert!(!result.incomplete);
    let ready = result.draft.expect("Missing image-derived preview").ready;
    let l = &ready.draft.levels[0];
    println!(
        "Image: {} calls, {} tokens, {} rooms, {:.2} m², {} openings",
        result.calls,
        result.tokens,
        l.rooms.len(),
        l.area(),
        l.walls.iter().map(|w| w.openings.len()).sum::<usize>()
    );
    assert_eq!(l.rooms.len(), 2);
    assert!((l.area() - 21.).abs() < 2.);
    assert!(l.items.is_empty() && ready.draft.assets.is_empty() && l.blueprint.is_none());
    assert!(l.walls.iter().map(|w| w.openings.len()).sum::<usize>() >= 2);
    assert!(home.levels[0].walls.is_empty());
}

#[test]
fn related_references_are_reused_or_replaced_together_in_both_protocols() {
    let source = reference();
    let detail = image::RgbaImage::from_pixel(210, 330, image::Rgba([61, 84, 93, 255]));
    let detail = Attachment::decode(&exchange::png(&detail).unwrap()).unwrap();
    let home = Project::blank();
    let past = [
        Exchange {
            images: vec![source.clone()],
            question: "First".into(),
            ..Default::default()
        },
        Exchange {
            images: vec![source.clone(), detail.clone()],
            question: "Second".into(),
            ..Default::default()
        },
        Exchange {
            question: "What scale?".into(),
            ..Default::default()
        },
    ];
    for api in [config::Api::Chat, config::Api::Responses] {
        let profile = Profile {
            api,
            ..Default::default()
        };
        for new_image in [std::slice::from_ref(&source), &[]] {
            let req = Request {
                profile: &profile,
                key: None,
                project: &home,
                level: 0,
                selection: &[],
                history: &past,
                question: "Seven metres",
                images: new_image,
                web_search: false,
                live_preview: false,
                pending: &[],
                read_only: false,
                language: "",
            };
            let (m, active) = messages(&req).unwrap();
            let expected = if new_image.is_empty() { 2 } else { 1 };
            assert_eq!(active.len(), expected);
            let i = if !new_image.is_empty() { 7 } else { 3 };
            assert_eq!(m[1]["content"], "First");
            assert_eq!(m.iter().filter(|v| v["content"].is_array()).count(), 1);
            assert_eq!(m[i]["content"].as_array().unwrap().len(), expected + 1);
            if new_image.is_empty() {
                assert!(m[i]["content"][2].to_string().contains(&detail.data_url()));
            } else {
                assert!(
                    !m.iter()
                        .any(|message| message.to_string().contains(&detail.data_url()))
                );
            }
            let image = &m[i]["content"][1];
            if profile.responses() {
                assert_eq!(image["type"], "input_image");
                assert_eq!(image["image_url"], source.data_url());
            } else {
                assert_eq!(image["type"], "image_url");
                assert_eq!(image["image_url"]["url"], source.data_url());
            }
        }
        let mut history = past.clone();
        history[2].answer = "z".repeat(48 * 1024);
        let req = Request {
            profile: &profile,
            key: None,
            project: &home,
            level: 0,
            selection: &[],
            history: &history,
            question: "New topic",
            images: &[],
            web_search: false,
            live_preview: false,
            pending: &[],
            read_only: false,
            language: "",
        };
        let (m, image) = messages(&req).unwrap();
        assert_eq!(m.len(), 2);
        assert!(image.is_empty());
    }
}

#[test]
fn creating_an_apartment_streams_valid_stages_only_on_initial_build() {
    let home = Project::blank();
    let profile = Profile::default();
    let stop = AtomicBool::new(false);
    let req = Request {
        profile: &profile,
        key: None,
        project: &home,
        level: 0,
        selection: &[],
        history: &[],
        question: "A T3",
        images: &[],
        web_search: false,
        live_preview: true,
        pending: &[],
        read_only: false,
        language: "French",
    };
    let spec = assistant::Apartment {
        bedrooms: 2,
        area_m2: None,
        furnished: None,
        names: None,
    };
    let commands = spec.commands(&home, 0, &stop).unwrap();
    let ready = assistant::checked_preview(&home, 0, commands, &stop).unwrap();
    for initial in [true, false] {
        let mut frames = vec![];
        show_preview(&req, &ready, initial, &stop, &mut |event| {
            let Progress::Preview(frame) = event else {
                panic!("Unexpected event")
            };
            frame.project.validate().unwrap();
            assert_eq!(
                frame.project,
                home.preview(0, &ready.commands[..frame.edits]).unwrap()
            );
            frames.push(frame.edits);
        });
        if initial {
            assert!(frames.len() >= 3 && frames.windows(2).all(|p| p[0] < p[1]));
        } else {
            assert_eq!(frames.len(), 1);
        }
        assert_eq!(frames.last(), Some(&ready.commands.len()));
    }
    assert!(home.levels[0].rooms.is_empty());
}
#[test]
#[ignore = "requires a vision and tool provider, may use billable tokens"]
fn live_provider_furniture() {
    if std::env::var("OH3D_TEST_FURNITURE").as_deref() != Ok("1") {
        return;
    }
    // A synthetic studio view exercises the whole image path without
    // transmitting any user photograph, saved design or other private data.
    let reference: Command=serde_json::from_value(json!({
        "op":"build_furniture","at":[0,0],"design":{
            "name":"Test","materials":[{"name":"timber","finish":"oak"},{"name":"iron","finish":"metal","color":[30,30,30]}],
            "parts":[
                {"name":"Stand","shape":"frame","material":"iron","size":[300,300,800],"thickness":16,"rail_height":74},
                {"name":"Sides","shape":"box","material":"timber","at":[16,0,90],"size":[12,300,694],"count":2,"step":[256,0,0]},
                {"name":"Top","shape":"box","material":"timber","at":[16,16,784],"size":[268,268,16]},
                {"name":"Back","shape":"box","material":"timber","at":[28,12,90],"size":[244,4,694]},
                {"name":"Bottom","shape":"drawer","material":"timber","at":[29,17,100],"size":[242,281,168],"extension":148,"notch":[82,30]},
                {"name":"Upper","shape":"drawer","material":"timber","at":[29,17,271],"size":[242,281,168],"count":3,"step":[0,0,171],"notch":[82,30]}
            ]
        }
    })).unwrap();
    let studio = Project::blank().preview(0, &[reference]).unwrap();
    let raster = render::PhotoPreview::new(&studio, &studio.levels[0].items[0])
        .unwrap()
        .picture(-0.49, 0.22);
    let image = Attachment::decode(&exchange::png(&raster).unwrap()).unwrap();
    let mut home = Project::blank();
    Command::AddRoom {
        a: Point::ZERO,
        b: pt(4100., 3300.),
    }
    .apply(&mut home, 0)
    .unwrap();
    let profile = test_profile();
    let stop = AtomicBool::new(false);
    let mut stages = 0;
    let result=ask(Request{
        profile:&profile,key:None,project:&home,level:0,selection:&[],history:&[],
        question:"Reproduis le meuble de la photo dans la pièce, y compris les détails visibles et les textures. Dimensions fermé 30 × 30 × 80 cm. Respecte la pose de la photo et garde un exemplaire dans mon catalogue.",
        images:std::slice::from_ref(&image),web_search:false,live_preview:true,pending:&[],read_only:false,language:"French"
    },&stop,|event| match event {
        Progress::Preview(_)=>stages+=1,
        Progress::Tool{name,error}=>println!("Tool {name} accepted {}",error.is_none()),
        _=>()
    }).expect("Furniture provider chat");
    assert!(!result.incomplete);
    let ready = result.draft.expect("Missing furniture preview").ready;
    let items = &ready.draft.levels[0].items;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    let design = furniture::Design::read(&ready.draft, item).unwrap();
    let drawers: usize = design
        .parts
        .iter()
        .filter(|p| p.shape == furniture::Shape::Drawer)
        .map(|p| p.count)
        .sum();
    let textures = design
        .materials
        .iter()
        .filter(|m| m.swatch.is_some())
        .count();
    println!(
        "Furniture: {} calls, {} tokens, {} stages, {} parts, {} drawers, {} materials, {} samples, {} × {} × {} mm",
        result.calls,
        result.tokens,
        stages,
        design.parts.len(),
        drawers,
        design.materials.len(),
        textures,
        item.width,
        item.depth,
        item.height
    );
    assert!(stages > 0 && design.materials.len() >= 2 && design.parts.len() >= 4);
    assert!(textures >= 1 && drawers == 4);
    assert!(
        (item.width - 300.).abs() < 12. && (item.height - 800.).abs() < 12. && item.depth > 330.
    );
    assert!(
        ready
            .draft
            .custom
            .iter()
            .any(|i| i.library_key() == item.library_key())
    );
    assert_eq!(home.preview(0, &ready.commands).unwrap(), ready.draft);
    assert!(home.custom.is_empty() && home.assets.is_empty() && home.levels[0].items.is_empty());
}

/// A single shopping request, separately gated from the chat suite. No
/// project, chat or shopping preferences are read and no retailer is visited.
#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires a search provider and may incur web-search charges"]
fn live_provider_local_prices() {
    if std::env::var("OH3D_TEST_PRICE_SEARCH").as_deref() != Ok("1") {
        return;
    }
    let mut profile = test_profile();
    profile.api = match std::env::var("OH3D_AI_API").as_deref() {
        Ok("chat") => config::Api::Chat,
        Ok("responses") => config::Api::Responses,
        _ => config::Api::Auto,
    };
    let market = shopping::Market {
        country: "FR".into(),
        city: "Lyon".into(),
    };
    let item = shopping::Product {
        kind: "Furniture",
        name: "Dining chair".into(),
        details: "Wood, oak finish".into(),
        unit: "item",
    };
    let answer = run(
        &AtomicBool::new(false),
        shopping::search(
            &profile,
            None,
            &market,
            shopping::PriceRange::MidRange,
            &[item],
            None,
        ),
    )
    .expect("Provider supports web search with source links");
    let found = answer
        .get(&(0, shopping::PriceRange::MidRange))
        .expect("A cited mid-range dining chair offer for France");
    assert!(found.url.starts_with("https://"));
    assert!(found.price > 0. && found.currency == "EUR");
}

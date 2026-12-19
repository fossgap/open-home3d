use home_model::{assistant::suggest, scene::*, *};
use std::io::Cursor;
#[test]
fn measured_storage_requests_search_with_the_final_size_then_undo_together() {
    let p = Project::prototype();
    let commands=suggest(&p,0,"Add a wardrobe 210 x 60 x 220 cm with three compartments, four shelves and 2 drawers in the bedroom",0,None).unwrap();
    let draft = p.preview(0, &commands).unwrap();
    let i = &draft.levels[0].items[0];
    assert_eq!([i.width, i.depth, i.height], [2100., 600., 2200.]);
    assert_eq!(i.sections, 3);
    assert!(
        i.cabinet()
            .unwrap()
            .bays
            .iter()
            .all(|b| b.shelves == 4 && b.drawers == 2 && !b.rail)
    );
    assert!(collisions(&draft.levels[0], i).is_empty());
    let mut history = History::new(p.clone());
    history.commit("Fitted wardrobe", draft).unwrap();
    assert!(history.undo());
    assert_eq!(history.project(), &p);
    for text in [
        "Add a wardrobe 99 m wide with 4 bays",
        "Place a wardrobe with 21 sections",
        "Add a wardrobe with 300 shelves",
    ] {
        assert!(suggest(&p, 0, text, 0, None).is_err(), "{text}");
    }
}
#[test]
fn per_bay_dimensions_faces_and_fittings_survive_projects_and_clipboards() {
    let mut p = Project::blank();
    let id = p.add_item(0, "wardrobe", Point::ZERO).unwrap();
    let command =
        serde_json::from_value::<Command>(serde_json::json!({"op":"configure","id":id,"settings":{
        "type":"cabinet","board":22.,"plinth":60.,"pull":"knob","bays":[
            {"weight":2,"front":"slatted","rail":true,"shelves":1},
            {"weight":1,"front":"open","shelves":4,"drawers":2},
            {"weight":1,"front":"framed","shelves":3},
            {"weight":2,"front":"double","shelves":0,"drawers":3}
        ]}}))
        .unwrap();
    let p = p.preview(0, &[command]).unwrap();
    let stored = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    let mut other = Project::blank();
    let clipboard = Clipboard::copy(&stored, 0, &[id]).unwrap();
    let other_id = clipboard.paste(&mut other, 0, Point::ZERO).unwrap()[0];
    let mut i = other.levels[0].item(other_id).unwrap().clone();
    assert_eq!(i.cabinet(), p.levels[0].item(id).unwrap().cabinet());
    let mut config = i.cabinet().unwrap().clone();
    let widths: Vec<_> = config
        .bays
        .iter()
        .map(|b| config.clear_width(&i, b))
        .collect();
    assert_eq!(widths[0], 2. * widths[1]);
    assert!((widths.iter().sum::<f64>() + 5. * 22. - i.width).abs() < 0.001);
    let mesh = furniture_mesh(&i, &other).0;
    assert!(mesh.triangle_count() > 750);
    config.show_doors = false;
    i.configure(Construction::Cabinet(config.clone())).unwrap();
    let open = furniture_mesh(&i, &other).0;
    assert!(open.triangle_count() < mesh.triangle_count());
    let (a, b) = open.bounds();
    assert!((b.x - a.x - i.width as f32 * 0.001).abs() < 1e-5);
    config.bays.clear();
    assert!(i.configure(Construction::Cabinet(config)).is_err());
}
#[test]
fn commands_reject_unknown_fields_wrong_kinds_and_locked_items() {
    let mut p = Project::blank();
    let id = p.add_item(0, "stairs", Point::ZERO).unwrap();
    let cmd = Command::Configure {
        id,
        settings: Construction::Stairs(StairOptions {
            risers: 18,
            ..Default::default()
        }),
    };
    let mut q = p.preview(0, std::slice::from_ref(&cmd)).unwrap();
    let mut data = serde_json::to_value(&cmd).unwrap();
    data["settings"]["extra"] = true.into();
    assert!(serde_json::from_value::<Command>(data).is_err());
    q.levels[0].items[0].locked = true;
    assert!(q.preview(0, &[cmd]).is_err());
    assert!(
        p.preview(
            0,
            &[Command::Configure {
                id,
                settings: Construction::Cabinet(Default::default())
            }]
        )
        .is_err()
    );
}

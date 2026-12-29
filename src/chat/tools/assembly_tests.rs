use super::{tests::workspace, *};
use crate::chat::{self, Attachment, Progress, Request};
use home_model::furniture::Design;
use image::{Rgba, RgbaImage};

fn picture() -> Attachment {
    let pixels = RgbaImage::from_fn(160, 160, |x, y| {
        if x < 80 && y < 80 {
            Rgba([45, 88, 154, 255])
        } else {
            Rgba([204, 161, 125, 255])
        }
    });
    Attachment::decode(&exchange::png(&pixels).unwrap()).unwrap()
}
fn console() -> Value {
    json!({"name":"Console","materials":[{"name":"blue","finish":"metal","color":[34,42,110]},
    {"name":"birch","finish":"oak","sample":[0.56,0.64,0.90,0.85]}],
    "parts":[
        {"name":"frame","shape":"frame","size":[800,400,760],"thickness":18,"material":"blue"},
        {"name":"top","shape":"box","at":[0,0,760],"size":[800,400,24],"radius":3,"material":"birch"},
        {"name":"tray","shape":"drawer","at":[20,18,552],"size":[760,380,180],"notch":[85,40],"material":"birch"}
    ]})
}

#[test]
fn photo_build_and_partial_revisions_replay_and_share_no_pixels() {
    let mut p = Project::blank();
    Command::AddRoom {
        a: Point::ZERO,
        b: pt(4500., 3200.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let mut ws = workspace(&p);
    let image = picture();
    ws.images = std::slice::from_ref(&image);
    let pixel = ws
        .call("sample_material", r#"{"sample":[0.08,0.04,0.30,0.4]}"#)
        .unwrap();
    assert_eq!(pixel["average_rgb"], json!([45, 88, 154]));
    let mut create = console();
    create["room"] = json!(p.levels[0].rooms[0].id);
    let first = ws.call("build_furniture", &create.to_string()).unwrap();
    let id = first["furniture"]["id"].as_u64().unwrap();
    assert!(first["requires_user_approval"] == true && first["applied"] == false);
    assert_eq!(first["furniture"]["size_mm"], json!([800., 400., 784.]));
    let before = ws.proposal.as_ref().unwrap().ready.draft.clone();
    let center = before.levels[0].item(id).unwrap().pos;
    let angle = before.levels[0].item(id).unwrap().angle;
    assert!(before.levels[0].rooms[0].contains(center));
    assert!(p.assets.is_empty() && p.custom.is_empty());
    let saved = ws.call("list_catalog", r#"{"query":"Console"}"#).unwrap();
    assert!(
        saved["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["kind"] == first["furniture"]["catalogue_kind"])
    );
    ws.images = &[];
    let info = ws
        .call("inspect_furniture", &json!({"id":id,"limit":1}).to_string())
        .unwrap();
    assert_eq!(info["next_offset"], 1);
    assert_eq!(info["materials"][1]["photo_texture"], true);
    let text = info.to_string();
    assert!(!text.contains("swatch") && !text.contains("base64") && text.len() < 1200);
    assert!(before.assets.keys().all(|k| !text.contains(k)));
    let summary = ws.call("get_project", "{}").unwrap();
    assert_eq!(summary["items"][0]["kind"], info["catalogue_kind"]);
    for msg in [&first, &summary, &ws.call("inspect_objects", "{}").unwrap()] {
        let public = msg.to_string();
        assert!(before.assets.keys().all(|k| !public.contains(k)));
    }
    let invalid = json!({"id":id,"parts":[{"name":"tray","extension":2000}]});
    assert!(ws.call("build_furniture", &invalid.to_string()).is_err());
    assert_eq!(ws.proposal.as_ref().unwrap().ready.draft, before);
    assert!(ws.rejected.is_some());
    let revise = json!({"id":id,"materials":[{"name":"blue","color":[15,17,18]}],
        "parts":[{"name":"tray","extension":152},{"name":"frame","thickness":16}]});
    let result = ws.call("build_furniture", &revise.to_string()).unwrap();
    assert!(ws.rejected.is_none());
    assert_eq!(result["furniture"]["id"], id);
    assert_eq!(result["furniture"]["size_mm"], json!([800., 550., 784.]));
    let ready = &ws.proposal.as_ref().unwrap().ready;
    assert_eq!(ready.commands.len(), 1);
    let home = &ready.draft;
    assert_eq!(home.custom.len(), 1);
    assert_eq!(home.assets.len(), 2);
    assert_eq!(home.custom[0].depth, 550.);
    assert_eq!(home.levels[0].items.len(), 1);
    let item = home.levels[0].item(id).unwrap();
    assert!(
        item.pos
            .distance(center + rotate(pt(0., 75.), angle.to_radians()))
            < 0.001
    );
    let design = Design::read(home, item).unwrap();
    assert_eq!(design.materials[0].color, Some([15, 17, 18]));
    assert_eq!(
        design.materials[1]
            .swatch
            .as_ref()
            .unwrap()
            .average()
            .unwrap(),
        [204, 161, 125]
    );
    assert_eq!(design.parts[0].thickness, Some(16.));
    assert_eq!(design.parts[2].notch, Some([85., 40.]));
    assert_eq!(p.preview(0, &ready.commands).unwrap(), *home);
    let preset = item.library_key().to_string();
    assert!(
        ws.call(
            "plan_layout",
            &json!({"task":"place","kind":preset,"room":p.levels[0].rooms[0].id}).to_string()
        )
        .is_ok()
    );
    let ready = ws.proposal.unwrap().ready;
    assert_eq!(ready.draft.levels[0].items.len(), 2);
    assert_eq!(ready.draft.assets.len(), 2);
}
#[test]
fn construction_is_scoped_to_approved_tools_and_explicit_images() {
    let p = Project::blank();
    let mut ws = workspace(&p);
    let mut create = console();
    assert!(ws.call("build_furniture", &create.to_string()).is_err());
    assert!(
        ws.call("sample_material", r#"{"sample":[0,0,1,1]}"#)
            .is_err()
    );
    let image = picture();
    ws.images = std::slice::from_ref(&image);
    ws.editable = false;
    assert!(ws.call("build_furniture", &create.to_string()).is_err());
    let names = |edit, img| {
        schema(edit, img)
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert!(!names(false, true).contains(&"build_furniture".into()));
    assert!(names(true, true).contains(&"sample_material".into()));
    assert!(!names(true, false).contains(&"sample_material".into()));
    ws.editable = true;
    for (field, val) in [
        ("sample", json!([-1, 0, 2, 1])),
        ("file", json!("/etc/passwd")),
        ("url", json!("https://example.invalid")),
        ("swatch", json!("anything")),
    ] {
        let mut bad = create.clone();
        bad["materials"][1][field] = val;
        assert!(ws.call("build_furniture", &bad.to_string()).is_err());
    }
    assert!(ws.proposal.is_none());
    create["catalogue"] = json!(false);
    ws.call("build_furniture", &create.to_string()).unwrap();
    let draft = &ws.proposal.as_ref().unwrap().ready;
    assert!(draft.draft.custom.is_empty());
    let repeat = json!({"commands":draft.commands});
    assert!(ws.call("propose_edits", &repeat.to_string()).is_err());
    assert!(
        ws.call(
            "build_furniture",
            r#"{"id":2,"remove_materials":["birch"]}"#
        )
        .is_err()
    );
    ws.call("build_furniture",r#"{"id":2,"remove_parts":["tray"],"parts":[{"name":"top","material":"blue"}],"remove_materials":["birch"]}"#).unwrap();
    let item = &ws.proposal.as_ref().unwrap().ready.draft;
    assert_eq!(item.assets.len(), 1);
    assert!(item.custom.is_empty());
    let mut locked = item.clone();
    locked.levels[0].items[0].locked = true;
    assert!(
        workspace(&locked)
            .call("build_furniture", r#"{"id":2,"name":"Renamed"}"#)
            .is_err()
    );
    ws.call(
        "propose_edits",
        r#"{"replace":true,"commands":[{"op":"place","kind":"plant","at":[100,200]}]}"#,
    )
    .unwrap();
    assert!(ws.proposal.unwrap().ready.draft.assets.is_empty());
}
#[test]
fn live_stages_are_private_and_aligned_to_the_final_piece() {
    let p = Project::blank();
    let mut ws = workspace(&p);
    let image = picture();
    ws.images = std::slice::from_ref(&image);
    ws.call("build_furniture", &console().to_string()).unwrap();
    let ready = ws.proposal.unwrap().ready;
    let profile = chat::config::Profile::default();
    let req = Request {
        profile: &profile,
        key: None,
        project: &p,
        level: 0,
        selection: &[],
        history: &[],
        question: "Build this",
        images: std::slice::from_ref(&image),
        web_search: false,
        live_preview: true,
        pending: &[],
        read_only: false,
        language: "English",
    };
    let mut stages = vec![];
    chat::show_preview(&req, &ready, true, ws.stop, &mut |event| {
        if let Progress::Preview(frame) = event {
            stages.push(frame.project);
        }
    });
    assert_eq!(stages.len(), 3);
    assert_eq!(stages.last().unwrap(), &ready.draft);
    for (n, stage) in stages.iter().enumerate() {
        let item = &stage.levels[0].items[0];
        assert_eq!(Design::read(stage, item).unwrap().parts.len(), n + 1);
        assert!(item.pos.length() < 0.01);
        assert_eq!(stage.custom.len(), usize::from(n == 2));
        stage.validate().unwrap();
    }
    assert!(p.levels[0].items.is_empty() && p.assets.is_empty());
}
#[test]
fn two_builds_can_be_revised_independently_without_intermediate_catalogue_entries() {
    let source = Project::blank();
    let mut ws = workspace(&source);
    let image = picture();
    ws.images = std::slice::from_ref(&image);
    let mut table = console();
    let a = ws.call("build_furniture", &table.to_string()).unwrap()["furniture"]["id"]
        .as_u64()
        .unwrap();
    table["name"] = json!("Second console");
    let b = ws.call("build_furniture", &table.to_string()).unwrap()["furniture"]["id"]
        .as_u64()
        .unwrap();
    let stage = &ws.proposal.as_ref().unwrap().ready.draft;
    let second = stage.levels[0].item(b).unwrap().clone();
    let old_model = stage.levels[0].item(a).unwrap().model.clone().unwrap();
    let adjust = json!({"id":a,"materials":[{"name":"birch","finish":"oak","roughness":0.44}],
        "parts":[{"name":"tray","extension":50}]});
    ws.images = &[];
    ws.call("build_furniture", &adjust.to_string()).unwrap();
    let ready = ws.proposal.unwrap().ready;
    assert_eq!(ready.commands.len(), 2);
    assert_eq!(ready.draft.custom.len(), 2);
    assert!(!ready.draft.assets.contains_key(&old_model));
    assert_eq!(ready.draft.levels[0].item(b), Some(&second));
    let revised = ready.draft.levels[0].item(a).unwrap();
    let design = Design::read(&ready.draft, revised).unwrap();
    assert_eq!(design.parts[2].extension, Some(50.));
    assert!(design.materials[1].swatch.is_some());
    assert_eq!(design.materials[1].roughness, Some(0.44));
    assert_eq!(source.preview(0, &ready.commands).unwrap(), ready.draft);
}
#[test]
fn revising_a_resized_one_off_retires_just_its_own_unused_generated_assets() {
    let mut source = Project::blank();
    let other = source
        .asset(vec![1, 2, 3], "untouched".into(), "image/png", "A", "B")
        .unwrap();
    let image = picture();
    let mut ws = workspace(&source);
    ws.images = std::slice::from_ref(&image);
    let mut table = console();
    table["angle"] = json!(90.);
    table["catalogue"] = json!(false);
    let a = ws.call("build_furniture", &table.to_string()).unwrap()["furniture"]["id"]
        .as_u64()
        .unwrap();
    let mut first = ws.proposal.unwrap().ready.draft;
    let placed = &mut first.levels[0].items[0];
    placed.depth *= 1.5;
    placed.width *= 0.5;
    placed.elevation = 100.;
    placed.price = 130.;
    let owned = placed.asset_keys().cloned().collect::<Vec<_>>();
    assert_eq!(owned.len(), 2);
    let mut ws = workspace(&first);
    let patch = json!({"id":a,"parts":[{"name":"tray","extension":102}],
        "materials":[{"name":"birch","color":[133,43,43],"finish":"matte"}]});
    ws.call("build_furniture", &patch.to_string()).unwrap();
    let second = ws.proposal.unwrap().ready.draft;
    let revised = second.levels[0].item(a).unwrap();
    assert_eq!(revised.width, 400.);
    assert_eq!(revised.depth, 750.);
    assert!(revised.pos.distance(pt(-75., 0.)) < 0.01);
    assert_eq!((revised.elevation, revised.price), (100., 130.));
    assert!(second.custom.is_empty());
    assert!(
        owned
            .iter()
            .all(|k| !second.assets.contains_key(k) && first.assets.contains_key(k))
    );
    assert_eq!(second.assets.get(&other), source.assets.get(&other));
    assert!(
        Design::read(&second, revised).unwrap().materials[1]
            .swatch
            .is_none()
    );
}

#[test]
fn one_attached_patch_can_finish_a_whole_room_and_a_vanity_without_resending_texels() {
    let mut p = Project::blank();
    Command::AddRoom {
        a: Point::ZERO,
        b: pt(4500., 3200.),
    }
    .apply(&mut p, 0)
    .unwrap();
    let room = p.levels[0].rooms[0].id;
    let id = p.add_item(0, "twin-basin", pt(1050., 580.)).unwrap();
    let original = p.clone();
    let mut ws = workspace(&p);
    let images = [picture(), picture()];
    ws.images = &images;
    let measured = ws
        .call(
            "sample_material",
            r#"{"image":2,"sample":[0.56,0.64,0.90,0.85]}"#,
        )
        .unwrap();
    assert_eq!(measured["sample_id"], 1);
    assert_eq!(measured["average_rgb"], json!([204, 161, 125]));
    let floor = json!({"target":"floor","ids":[room],"finish":"oak","product":"Pale","size_mm":[900,160],
        "sample_id":1,"color":[1,2,3]});
    let args = json!({"finishes":[floor]}).to_string();
    let report = ws.call("apply_finishes", &args).unwrap();
    let proof = &report["products"]["checked"][0]["material"];
    assert_eq!(proof["color"], measured["average_rgb"]);
    assert_eq!(proof["sampled"], true);
    assert_eq!(proof["has_source"], false);
    assert!(!report.to_string().contains("swatch"));
    let fixture = ws
        .call(
            "fit_vanity",
            &json!({
                "id":id,"product":"Ash","sample_id":1,"finish":"oak","drawer_rows":2,"basins":2,
                "cabinet_mm":[1200,460,640],"top_mm":[1210,470,20],"feet_mm":240
            })
            .to_string(),
        )
        .unwrap();
    assert_eq!(
        fixture["products"]["checked"][0]["cabinet_rgb"],
        measured["average_rgb"]
    );
    let mut piece = console();
    piece["materials"][1] = json!({"name":"birch","finish":"oak","sample_id":1});
    piece["room"] = json!(room);
    let built = ws.call("build_furniture", &piece.to_string()).unwrap();
    let placed = built["furniture"]["id"].as_u64().unwrap();
    let preview = &ws.proposal.as_ref().unwrap().ready.draft;
    let level = &preview.levels[0];
    assert_eq!(
        level.room(room).unwrap().surface.representative_color(),
        [204, 161, 125]
    );
    for item in [level.item(id).unwrap(), level.item(placed).unwrap()] {
        let design = Design::read(preview, item).unwrap();
        assert!(design.materials.iter().any(|m| {
            m.swatch
                .as_ref()
                .is_some_and(|s| s.average().unwrap() == [204, 161, 125])
        }));
    }
    assert_eq!(p, original);
    // A follow-up has no sample handles or pictures. An exact pending
    // finish can be retained when only the physical dimensions change.
    let mut revision = workspace(&p);
    revision.proposal = ws.proposal.take();
    let mut resize = json!({"finishes":[{"target":"floor","ids":[room],"finish":"oak",
        "product":"Pale","size_mm":[980,170]}]});
    let revised = revision
        .call("apply_finishes", &resize.to_string())
        .unwrap();
    let measured_floor = &revised["products"]["checked"][0]["material"];
    assert_eq!(measured_floor["color"], measured["average_rgb"]);
    assert_eq!(measured_floor["sampled"], true);
    assert_eq!(measured_floor["piece_mm"], json!([980., 170.]));
    let vanity = json!({"id":id,"product":"Ash","finish":"oak","drawer_rows":2,"basins":2,
        "cabinet_mm":[1200,460,650],"top_mm":[1210,470,20],"feet_mm":230});
    let revised = revision.call("fit_vanity", &vanity.to_string()).unwrap();
    assert_eq!(
        revised["products"]["checked"][0]["cabinet_rgb"],
        measured["average_rgb"]
    );
    assert_eq!(revised["products"]["checked"][0]["sampled"], true);
    assert!(revision.call("apply_finishes", &args).is_err());
    resize["replace"] = json!(true);
    assert!(
        revision
            .call("apply_finishes", &resize.to_string())
            .is_err()
    );
    resize["replace"] = json!(false);
    resize["finishes"][0]["product"] = json!("Another finish");
    assert!(
        revision
            .call("apply_finishes", &resize.to_string())
            .is_err()
    );
    resize["finishes"][0]["product"] = json!("Pale");
    resize["finishes"][0]["color"] = json!([54, 22, 12]);
    let manual = revision
        .call("apply_finishes", &resize.to_string())
        .unwrap();
    assert_eq!(
        manual["products"]["checked"][0]["material"]["sampled"],
        false
    );
    // IDs expire, and an external model cannot substitute bytes or paths.
    let mut fresh = workspace(&p);
    fresh.images = &images;
    assert!(fresh.call("apply_finishes", &args).is_err());
    assert!(fresh.call("build_furniture", &piece.to_string()).is_err());
    for name in ["swatch", "url", "source", "sample"] {
        let mut bad = floor.clone();
        bad[name] = json!("https://example.org/image");
        assert!(
            ws.call("apply_finishes", &json!({"finishes":[bad]}).to_string())
                .is_err()
        );
    }
}

use base64::{Engine, engine::general_purpose::STANDARD};
use home_model::{
    scene::{environment, load_panorama},
    *,
};
use std::io::Cursor;

#[test]
fn existing_project_keeps_the_hills_and_new_projects_use_a_credited_hdr() {
    let source = include_bytes!("fixtures/willow-v1.oh3d");
    let old = storage::decode(Cursor::new(source)).unwrap();
    assert_eq!(old.sun.horizon, Horizon::default());
    assert!(old.landscape_credit().is_none());
    assert!(
        serde_json::to_value(&old.sun)
            .unwrap()
            .get("horizon")
            .is_none()
    );
    let p = Project::duplex();
    let default = environment(&p).unwrap();
    assert_ne!(&default.display, scene::scenery());
    assert_eq!(default.display.dimensions(), (2048, 1024));
    let credit = p.landscape_credit().unwrap();
    assert!(credit.contains("Sergej Majboroda") && credit.contains("CC0"));
    assert_eq!(
        storage::digest(include_bytes!("../../../assets/environments/meadow_2k.hdr")),
        "a01892cfcb3882853f99783970d3162dbaf0758ba4bcf90c11e29681287cd8f4"
    );
}

#[test]
fn panorama_round_trips_with_yaw_exposure_and_unicode_credit() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("La hêtraie.png");
    let mut h = History::new(Project::prototype());
    let png = exchange::png(&image::RgbaImage::from_fn(160, 80, |x, _| {
        if x < 80 {
            image::Rgba([145, 94, 18, 255])
        } else {
            image::Rgba([20, 75, 134, 255])
        }
    }))
    .unwrap();
    std::fs::write(&file, &png).unwrap();
    let north = h.project().sun.direction();
    h.change("Load panorama", |p| {
        load_panorama(p, &file)?;
        p.sun.horizon.turn = 90;
        p.sun.horizon.exposure = -10;
        let key = p.sun.horizon.asset().unwrap();
        p.assets.get_mut(key).unwrap().credit = "Zoë · Atelier".into();
        Ok(())
    })
    .unwrap();
    std::fs::rename(&file, dir.path().join("out-of-reach.png")).unwrap();
    assert_eq!(north, h.project().sun.direction());
    assert!(h.undo());
    assert!(h.project().assets.is_empty());
    assert!(h.redo());
    let current = h.project();
    let mut copy = storage::decode(Cursor::new(storage::bytes(current).unwrap())).unwrap();
    assert_eq!(&copy, current);
    assert_eq!(copy.remove_unused_assets(), 0);
    assert_eq!(copy.assets.values().next().unwrap().bytes.as_slice(), &png);
    let embedded = environment(&copy).unwrap();
    let adjusted = embedded.prepared(&copy.sun.horizon);
    // +90 degrees puts north's source quadrant to the east. At -1 EV, the
    // emitted linear energy halves before the sRGB display conversion.
    assert_eq!(adjusted[(256, 512)].0, [15, 55, 98, 255]);
    assert_eq!(adjusted[(1280, 512)].0, [106, 69, 13, 255]);
    let page = String::from_utf8(exchange::html(&copy, 0).unwrap()).unwrap();
    let content = |prefix| {
        STANDARD
            .decode(
                page.split_once(prefix)
                    .unwrap()
                    .1
                    .split_once('\'')
                    .unwrap()
                    .0,
            )
            .unwrap()
    };
    let embedded_sky = content("const scenery=await createImageBitmap(new Blob([decode('");
    assert_eq!(
        image::load_from_memory(&embedded_sky).unwrap().into_rgba8(),
        *adjusted
    );
    let data: serde_json::Value =
        serde_json::from_slice(&content("const tour=parse(decode('")).unwrap();
    assert!(
        data["skyCredit"]
            .as_str()
            .unwrap()
            .contains("Zoë · Atelier")
    );
    assert!(!page.contains("La hêtraie.png"));
    copy.sun.horizon.source = Landscape::Hills;
    assert_eq!(copy.remove_unused_assets(), 1);
    copy.validate().unwrap();
}

#[test]
fn only_valid_panoramas_can_replace_the_current_view() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("view.hdr");
    let mut p = Project::prototype();
    let original = p.clone();
    for bytes in [
        exchange::png(&image::RgbaImage::new(72, 73)).unwrap(),
        b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4096 +X 8192\n".to_vec(),
        b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 64 +X 128\n".to_vec(),
    ] {
        std::fs::write(&file, bytes).unwrap();
        assert!(load_panorama(&mut p, &file).is_err());
        assert_eq!(p, original);
    }
    p.sun.horizon.source = Landscape::Image(String::from("unknown"));
    assert!(p.validate().is_err());
    p.sun.horizon = Horizon {
        turn: -181,
        ..Default::default()
    };
    assert!(p.validate().is_err());
    p.sun.horizon = Horizon {
        exposure: 31,
        ..Default::default()
    };
    assert!(p.validate().is_err());
}

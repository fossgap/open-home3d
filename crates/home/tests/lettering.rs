use home_model::{
    exchange::{Drawing, Mark, Paper},
    *,
};
use serde_json::json;

fn label() -> Command {
    serde_json::from_value(json!({
        "op":"note", "at":[1200, 900], "text":"Séjour & repas\n<desk>",
        "style": {
            "font":"liberation_serif", "size":18, "italic":true,
            "underline":true, "background":[248,225,171], "color":[174,47,99], "align":"left", "angle":90
        }
    })).unwrap()
}

#[test]
fn old_labels_and_dimensions_keep_their_serialized_form() {
    for end in [None, Some(pt(500., 0.))] {
        let old = json!({"id":3, "pos":[0.0,0.0], "text":"Old", "end":end});
        let note: Note = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(note.style, LabelStyle::default());
        assert_eq!(serde_json::to_value(note).unwrap(), old);
    }
    let mut p = Project::blank();
    let mut command: Command =
        serde_json::from_value(json!({"op":"note","at":[0,0],"text":"A"})).unwrap();
    let Command::Note { ref mut style, .. } = command else {
        unreachable!()
    };
    style.size = 0;
    assert!(command.apply(&mut p, 0).is_err());
    assert_eq!(p, Project::blank());
    label().apply(&mut p, 0).unwrap();
    p.levels[0].notes[0].style.angle = f64::NAN;
    assert!(p.validate().is_err());
}

#[test]
fn labels_survive_history_clipboard_rotation_and_storage() {
    let mut history = History::new(Project::blank());
    let id = history.execute(0, label()).unwrap().unwrap();
    let before = history.project().levels[0].notes[0].clone();
    assert_eq!(before.style.font, LabelFont::LiberationSerif);
    assert!(before.style.bold && before.style.italic && before.style.underline);
    assert!(history.undo());
    assert!(history.project().levels[0].notes.is_empty());
    assert!(history.redo());
    let mut p = history.project().clone();
    let copy = Clipboard::copy(&p, 0, &[id]).unwrap();
    copy.paste(&mut p, 0, pt(300., 0.)).unwrap();
    Command::Rotate { id, degrees: -135. }
        .apply(&mut p, 0)
        .unwrap();
    assert_eq!(p.levels[0].notes[0].style.angle, 315.);
    assert_eq!(p.levels[0].notes[1].style, before.style);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("note.oh3d");
    storage::save(&path, &p).unwrap();
    assert_eq!(storage::load(&path).unwrap(), p);
}

#[test]
fn sheets_use_coloured_rotated_multiline_type_and_real_font_variants() {
    let mut p = Project::blank();
    label().apply(&mut p, 0).unwrap();
    let drawing = Drawing::new(&p, 0, Paper::default()).unwrap();
    let anchors: Vec<_> = drawing
        .marks
        .iter()
        .filter_map(|m| match m {
            Mark::Label {
                at,
                size,
                style: Some(_),
                ..
            } => {
                assert!((*size - 6.35).abs() < 1e-6);
                Some(*at)
            }
            _ => None,
        })
        .collect();
    assert_eq!(anchors.len(), 2);
    assert!(anchors[0].x > anchors[1].x && anchors[0].y > anchors[1].y);
    let svg = drawing.svg();
    for token in [
        "Liberation Serif",
        "font-weight=\"bold\"",
        "font-style=\"italic\"",
        "rotate(90 ",
        "#ae2f63",
        "#f8e1ab",
        "Séjour &amp; repas",
        "&lt;desk&gt;",
    ] {
        assert!(svg.contains(token), "{token}");
    }
    let png = drawing.raster(1200).unwrap();
    for color in [[174, 47, 99, 255], [248, 225, 171, 255]] {
        assert!(png.pixels().filter(|p| p.0 == color).count() > 80);
    }
    let pdf = drawing.pdf();
    for font in LabelFont::ALL {
        let mut variants = std::collections::BTreeSet::new();
        for (bold, italic) in [(true, true), (true, false), (false, true), (false, false)] {
            let style = &mut p.levels[0].notes[0].style;
            style.font = font.clone();
            style.bold = bold;
            style.italic = italic;
            let d = Drawing::new(&p, 0, Paper::default()).unwrap();
            variants.insert(storage::digest(&d.pdf()));
        }
        assert_eq!(variants.len(), 4);
    }
    p.levels[0].notes[0].style.background = None;
    let transparent = Drawing::new(&p, 0, Paper::default()).unwrap();
    assert!(!transparent.svg().contains("#f8e1ab"));
    assert_ne!(transparent.pdf(), pdf);
}

#[test]
fn unavailable_system_families_round_trip_without_paths_or_font_bytes() {
    let mut p = Project::blank();
    label().apply(&mut p, 0).unwrap();
    let name = "Uninstalled 'Édition' & \"Plan\"";
    p.levels[0].notes[0].style.font = LabelFont::System(name.into());
    let saved = serde_json::to_value(&p).unwrap();
    assert_eq!(
        saved["levels"][0]["notes"][0]["style"]["font"],
        json!({"system": name})
    );
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("label.oh3d");
    storage::save(&file, &p).unwrap();
    assert_eq!(storage::load(&file).unwrap(), p);
    let drawing = Drawing::new(&p, 0, Paper::default()).unwrap();
    let svg = drawing.svg();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let family = document
        .descendants()
        .find(|n| n.has_tag_name("text") && n.text() == Some("Séjour & repas"))
        .unwrap()
        .attribute("font-family")
        .unwrap();
    assert!(family.contains("Édition") && family.contains("& \"Plan\""));
    p.levels[0].notes[0].style.font = LabelFont::Lato;
    let fallback = Drawing::new(&p, 0, Paper::default()).unwrap();
    assert!(drawing.pdf() == fallback.pdf());
    assert!(drawing.raster(800).unwrap() == fallback.raster(800).unwrap());
    for name in [
        "",
        "  ",
        "../font.ttf",
        "/etc/passwd",
        "Font\nOther",
        &"X".repeat(257),
    ] {
        p.levels[0].notes[0].style.font = LabelFont::System(name.into());
        assert!(p.validate().is_err());
    }
}

#[test]
fn installed_typefaces_drive_both_sheet_renderers() {
    let Some(name) = LabelFont::installed()
        .find(|f| matches!(*f, "DejaVu Serif" | "Noto Serif" | "FreeSerif" | "Georgia"))
    else {
        // Minimal headless systems can have no additional typefaces.
        return;
    };
    let mut p = Project::blank();
    label().apply(&mut p, 0).unwrap();
    let before = Drawing::new(&p, 0, Paper::default()).unwrap();
    let style = &mut p.levels[0].notes[0].style;
    style.font = LabelFont::System(name.into());
    assert!(style.font.resolve(style.bold, style.italic).is_some());
    let after = Drawing::new(&p, 0, Paper::default()).unwrap();
    assert!(after.svg().contains(name));
    assert!(before.pdf() != after.pdf());
    assert!(before.raster(1200).unwrap() != after.raster(1200).unwrap());
}

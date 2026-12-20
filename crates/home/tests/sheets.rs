use home_model::{exchange::*, *};
fn labels(d: &Drawing) -> Vec<&str> {
    d.marks
        .iter()
        .filter_map(|m| {
            if let Mark::Label { text, .. } = m {
                Some(text.as_str())
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn oblique_sections_cut_wall_solids_and_preserve_openings() {
    let mut p = Project::blank();
    let wall = p.add_wall(0, pt(0., -2200.), pt(0., 2200.));
    let paper = Paper {
        view: SheetView::Section,
        angle: 45.,
        ..Default::default()
    };
    let wall_size = |p: &Project| {
        let d = Drawing::new(p, 0, paper).unwrap();
        d.marks
            .into_iter()
            .filter_map(|m| match m {
                Mark::Path {
                    points,
                    fill: Some([66, 82, 99]),
                    ..
                } => {
                    let (lo, hi) = bounds(points.into_iter()).unwrap();
                    Some((hi - lo) * d.scale)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let cells = wall_size(&p);
    assert_eq!(cells.len(), 1);
    let apparent = p.levels[0].walls[0].thickness * 2.0_f64.sqrt();
    assert!((cells[0].x - apparent).abs() < 0.001);
    let cmd = Command::Open {
        height: None,
        sill: None,
        wall,
        kind: OpeningKind::Door,
        offset: 2200.,
        width: 900.,
    };
    let p = p.preview(0, &[cmd]).unwrap();
    let lintel = wall_size(&p);
    assert_eq!(lintel.len(), 1);
    assert!((lintel[0].y + p.levels[0].walls[0].openings[0].height - cells[0].y).abs() < 0.001);
    let mut bad = paper;
    bad.angle = f64::NAN;
    assert!(Drawing::new(&p, 0, bad).is_err());
}
#[test]
fn compass_views_follow_project_north_and_respect_hidden_furniture() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4200., 3100.)).unwrap();
    let width = |project: &Project, view: SheetView| {
        let d = Drawing::new(
            project,
            0,
            Paper {
                view,
                ..Default::default()
            },
        )
        .unwrap();
        let labels = labels(&d);
        assert!(labels[0].ends_with(view.label()));
        labels[2].to_string()
    };
    let south = width(&p, SheetView::South);
    let east = width(&p, SheetView::East);
    assert_ne!(south, east);
    assert_eq!(width(&p, SheetView::North), south);
    assert_eq!(width(&p, SheetView::West), east);
    p.sun.north = 90.;
    assert_eq!(width(&p, SheetView::South), east);
    p.add_item(0, "block", pt(1922., 5000.)).unwrap();
    assert_ne!(width(&p, SheetView::South), east);
    p.levels[0].layers[1].hidden = true;
    assert_eq!(width(&p, SheetView::South), east);
}
#[test]
fn plan_book_uses_floor_elevations_and_valid_pdf_offsets() {
    let mut p = Project::prototype();
    let floor = Level::new(p.id(), "Cellar", -2850.);
    p.levels.push(floor);
    p.room_rect(1, pt(900., 400.), pt(2100., 2000.)).unwrap();
    let paper = Paper::default();
    let cellar = Drawing::page(&p, 0, paper, true, 0).unwrap();
    assert!(labels(&cellar)[0].contains("Cellar"));
    let bytes = Output::Pdf.bytes(&p, 0, paper, 2400, true).unwrap();
    let pdf = String::from_utf8(bytes).unwrap();
    assert!(pdf.contains("/Count 2 /Kids [3 0 R 5 0 R]"));
    let (objects, table) = pdf.split_once("\nxref\n").unwrap();
    for (n, line) in table.lines().skip(2).take(6).enumerate() {
        let pos = line[..10].parse::<usize>().unwrap();
        assert!(objects[pos..].starts_with(&format!("{} 0 obj", n + 1)))
    }
    assert!(Output::Svg.bytes(&p, 0, paper, 1000, true).is_err());
    let mut set = Paper {
        view: SheetView::Set,
        angle: 22.,
        ..paper
    };
    assert_eq!(set.pages(&p, true), 8);
    assert_eq!(set.pages(&p, false), 7);
    set.scale = set.fit_scale(&p, 0, true).unwrap();
    for n in 0..set.pages(&p, true) {
        let page = Drawing::page(&p, 0, set, true, n).unwrap();
        let title = set.page_title(&p, 0, true, n).unwrap();
        assert!(labels(&page)[0].ends_with(&title));
        if n < 2 {
            assert!(labels(&page).contains(&"A") && labels(&page).contains(&"B"));
        }
    }
}

#[test]
fn the_printed_scale_bar_tracks_paper_ratio_and_project_units() {
    let mut p = Project::prototype();
    for (imperial, scale, text, mm) in [
        (false, 50., "2 m", 2000.),
        (false, 125., "5 m", 5000.),
        (true, 50., "5 ft", 1524.),
        (true, 100., "10 ft", 3048.),
    ] {
        p.imperial = imperial;
        for view in [SheetView::Plan, SheetView::East, SheetView::Section] {
            let drawing = Drawing::new(
                &p,
                0,
                Paper {
                    view,
                    scale,
                    ..Default::default()
                },
            )
            .unwrap();
            let start = drawing.marks.len();
            assert!(matches!(&drawing.marks[start-1], Mark::Label{text:t,..} if t==text));
            let (Mark::Label { at: left, .. }, Mark::Label { at: right, .. }) =
                (&drawing.marks[start - 2], &drawing.marks[start - 1])
            else {
                panic!("missing scale labels")
            };
            assert!((left.distance(*right) * scale - mm).abs() < 0.001);
            assert!(right.x < drawing.page.x * 0.5 - 55.);
        }
    }
}

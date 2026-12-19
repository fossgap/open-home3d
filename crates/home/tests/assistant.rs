use home_model::{assistant::*, *};
fn ask(p: &Project, text: &str) -> Vec<Command> {
    suggest(p, 0, text, 0, None).unwrap_or_else(|e| panic!("{text} · {e}"))
}
#[test]
fn edits_have_measured_units_and_history() {
    let p = Project::example();
    let sofa = p.levels[0].items.iter().find(|i| i.kind == "sofa").unwrap();
    let commands = ask(&p, "Move the sofa 10 cm east and paint the sofa sage");
    let draft = p.preview(0, &commands).unwrap();
    let next = draft.levels[0].item(sofa.id).unwrap();
    assert_eq!(next.pos, sofa.pos + pt(100., 0.));
    assert_eq!(next.surface.color, [146, 163, 129]);
    let mut h = History::new(p.clone());
    h.commit("Apply design", draft).unwrap();
    assert!(h.undo());
    assert_eq!(h.project(), &p);
    for (text, expected) in [
        ("move the sofa 0.1m east", 100.),
        ("move the sofa 12 in east", 304.8),
        ("move the sofa 1 ft east", 304.8),
    ] {
        let Command::Move { delta, .. } = ask(&p, text)[0] else {
            panic!()
        };
        assert!((delta.x - expected).abs() < 0.0001)
    }
    assert!(matches!(
        ask(&p, "resize the sofa 200 x 90 x 80 cm")[0],
        Command::Resize {
            width: 2000.,
            depth: 900.,
            height: 800.,
            ..
        }
    ));
    assert!(matches!(
        ask(&p, "rotate the armchair 20 degrees")[0],
        Command::Rotate { degrees: 20., .. }
    ));
    assert!(ask(&p, "Apply Scandinavian style").len() > 15);
    assert!(
        ask(
            &p,
            "Move the kitchen against the north wall and add an island"
        )
        .len()
            >= 9
    );
    for request in EXAMPLES {
        assert!(!ask(&p, request).is_empty())
    }
}
#[test]
fn abstains_or_rejects_bad_requests() {
    let mut p = Project::example();
    for request in [
        "do not delete the sofa",
        "Delete the dining chair",
        "delete the room",
        "random words",
        "turn off the internet",
        "[{\"op\":\"shell\"}]",
    ] {
        assert!(suggest(&p, 0, request, 0, None).is_err(), "{request}")
    }
    p.levels[0].layers[1].locked = true;
    assert!(suggest(&p, 0, "Paint the sofa blue", 0, None).is_err());
    assert!(suggest(&p, 0, "Add a lamp", 0, None).is_err());
}
#[test]
fn five_different_layouts_respect_the_door() {
    let p = Project::prototype();
    let mut results = std::collections::BTreeSet::new();
    for variant in 0..5 {
        let ops = suggest(&p, 0, "Furnish the living room", variant, None).unwrap();
        let q = p.preview(0, &ops).unwrap();
        let l = &q.levels[0];
        assert!(l.items.len() >= 3);
        assert!(warnings(&p, &q, 0).is_empty());
        let sofa = l.items.iter().find(|i| i.kind == "sofa").unwrap();
        let access = rectangle(
            sofa.pos + rotate(pt(0., sofa.depth * 0.5 + 310.), sofa.angle.to_radians()),
            pt(sofa.width * 0.9, 620.),
            sofa.angle.to_radians(),
        );
        assert!(
            !l.items
                .iter()
                .filter(|i| matches!(i.kind.as_str(), "lamp" | "plant"))
                .any(|i| overlap(&access, &i.points()))
        );
        assert_eq!(walk(l, pt(3660., 1560.), pt(900., 0.)), pt(4560., 1560.));
        results.insert(storage::fingerprint(&q).unwrap());
    }
    assert_eq!(results.len(), 5);
    let b = Project::blank();
    let p = b.preview(0, &ask(&b, "Draw a room 4x3m")).unwrap();
    assert_eq!(p.levels[0].area(), 12.);
}
#[test]
fn proposals_are_exclusive_and_bound_to_the_saved_revision() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("home.oh3d");
    let mut p = Project::example();
    storage::save(&file, &p).unwrap();
    let a = Proposal::new(&p, 0, "Edit".into(), ask(&p, "Paint the sofa blue")).unwrap();
    a.publish(&file).unwrap();
    assert!(a.publish(&file).is_err());
    assert_eq!(&storage::load(&file).unwrap(), &p);
    let entry = Proposal::read(&file).unwrap().unwrap();
    assert_eq!(a, entry);
    let mut other = entry.clone();
    other.message.clear();
    assert!(other.dismiss(&file).is_err());
    assert!(entry.preview(&p).is_ok());
    p.name.push('!');
    assert!(entry.preview(&p).is_err());
    entry.dismiss(&file).unwrap();
    assert!(Proposal::read(&file).unwrap().is_none());
    storage::save(&file, &p).unwrap();
    assert!(a.publish(&file).is_err())
}

#[test]
fn alder_kitchen_keeps_all_pieces_and_the_entire_run_clear() {
    let mut p = Project::example();
    let request = "Move the kitchen against the north wall and add an island";
    let proposal = ask(&p, request);
    let next = p.preview(0, &proposal).unwrap();
    let l = &next.levels[0];
    assert_eq!(l.items.len(), p.levels[0].items.len() + 1);
    assert_eq!(l.items.iter().filter(|i| i.kind == "island").count(), 1);
    for old in &p.levels[0].items {
        let i = l.item(old.id).unwrap();
        assert_eq!(i.surface, old.surface);
        assert!(
            collisions(l, i).is_empty(),
            "{} {:?}",
            i.name,
            collisions(l, i)
        );
        match i.kind.as_str() {
            "counter" | "sink" | "stove" => {
                assert!(i.pos.y < 440.);
                assert_eq!(i.angle, 0.);
            }
            "chair" | "plant" | "lamp" => {}
            _ => assert_eq!(i, old),
        }
    }
    assert!(warnings(&p, &next, 0).is_empty());
    let mut history = History::new(p.clone());
    history.commit("Kitchen", next).unwrap();
    assert!(history.undo());
    assert_eq!(history.project(), &p);
    p.levels[0]
        .items
        .iter_mut()
        .find(|i| i.kind == "chair")
        .unwrap()
        .locked = true;
    assert!(suggest(&p, 0, request, 0, None).is_err());
}

#[test]
fn conflicting_language_is_rejected_and_explicit_json_stays_reviewable() {
    let p = Project::example();
    let sofa = p.levels[0].items.iter().find(|i| i.kind == "sofa").unwrap();
    assert!(suggest(&p, 0, "Move the sofa 100 cm east", 0, None).is_err());
    let json = serde_json::to_string(&[Command::Move {
        id: sofa.id,
        delta: pt(1000., 0.),
    }])
    .unwrap();
    let q = p.preview(0, &ask(&p, &json)).unwrap();
    assert!(!warnings(&p, &q, 0).is_empty());
    assert!(suggest(&p, 0, "Move the armchair against the east wall", 0, None).is_err());
    let q = p
        .preview(0, &ask(&p, "Move the armchair against the north wall"))
        .unwrap();
    let chair = q.levels[0]
        .items
        .iter()
        .find(|i| i.kind == "chair")
        .unwrap();
    assert!(chair.pos.y < 530.);
    assert!(warnings(&p, &q, 0).is_empty());
}

#[test]
fn the_proposal_cannot_block_a_route_on_a_large_or_busy_floor() {
    for (width, depth, extras) in [
        (18000., 12000., 0),
        (7800., 6000., 500),
        (65000., 41000., 0),
    ] {
        let mut p = Project::blank();
        p.room_rect(0, Point::ZERO, pt(width, depth)).unwrap();
        for j in [1, 3] {
            let id = p.id();
            p.levels[0].walls[j]
                .openings
                .push(Opening::new(id, OpeningKind::Passage, depth * 0.5));
        }
        let id = p.id();
        let mut divider = make("screen-divider", id, pt(width * 0.5, depth * 0.5)).unwrap();
        divider.angle = 90.;
        divider.width = depth - 2000.;
        p.levels[0].items.push(divider);
        for k in 0..extras {
            let id = p.id();
            // The total floor occupancy must not disable route checks here.
            let i = make(
                "stool",
                id,
                pt(-1000. - 500. * (k % 100) as f64, 500. * (k / 100) as f64),
            )
            .unwrap();
            p.levels[0].items.push(i);
        }
        let resize = |width| Command::Resize {
            id,
            width,
            depth: 220.,
            height: 1700.,
        };
        let blocked = p.preview(0, &[resize(depth - 400.)]).unwrap();
        let level = &blocked.levels[0];
        assert!(collisions(level, level.item(id).unwrap()).is_empty());
        assert_eq!(
            warnings(&p, &blocked, 0),
            [format!("Blocks a walking route in {}", level.rooms[0].name)]
        );
        assert!(check_placement(&p, &blocked, 0).is_err());
        let open = p.preview(0, &[resize(depth - 1800.)]).unwrap();
        assert!(check_placement(&p, &open, 0).is_ok());
    }
}

#[test]
fn preserve_the_connections_in_both_halves_of_a_divided_room() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(8000., 6000.)).unwrap();
    // Two pairs of doors, with an existing divider between the west
    // and east pairs. A new divider in either half would cut its route.
    for j in [0, 2] {
        for offset in [2000., 6000.] {
            let id = p.id();
            p.levels[0].walls[j]
                .openings
                .push(Opening::new(id, OpeningKind::Passage, offset));
        }
    }
    let id = p.id();
    let mut spine = make("block", id, pt(4000., 3000.)).unwrap();
    spine.width = 90.;
    spine.depth = 5700.;
    p.levels[0].items.push(spine);
    for x in [2000., 6000.] {
        let mut divided = p.clone();
        let mut barrier = make("block", divided.id(), pt(x, 3000.)).unwrap();
        barrier.width = 3650.;
        barrier.depth = 90.;
        divided.levels[0].items.push(barrier);
        assert!(
            check_placement(&p, &divided, 0)
                .unwrap_err()
                .contains("walking route")
        );
    }
}

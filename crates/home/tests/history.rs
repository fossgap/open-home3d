use home_model::*;

fn record(h: &mut History, states: &mut Vec<Project>, change: impl FnOnce(&mut Project)) {
    let mut model = states.last().unwrap().clone();
    change(&mut model);
    assert_ne!(&model, states.last().unwrap());
    h.commit(&format!("Edit {}", states.len()), model.clone())
        .unwrap();
    assert_eq!(h.revision() as usize, states.len());
    states.push(model);
}

fn assert_state(h: &History, p: &Project) {
    assert_eq!(h.project(), p);
    assert_eq!(storage::fingerprint(h.project()), storage::fingerprint(p));
    h.project().validate().unwrap();
}

#[test]
fn reversible_changes_agree_with_snapshots_in_both_directions() {
    let p = Project::duplex();
    let mut h = History::new(p.clone());
    let mut states = vec![p];
    record(&mut h, &mut states, |p| {
        p.name.push_str(" · Colour study");
        p.imperial = !p.imperial;
        p.paint_cost += 5.;
        p.floor_cost += 3.;
        p.pricing.tax = 8.;
        p.sun.hour = 1.125;
        let l = &mut p.levels[1];
        l.elevation += 70.;
        l.name.push_str(" upstairs");
        l.layers[2].locked = true;
        l.shots.reverse();
        l.walls[1].surface.color = [177, 56, 110];
        l.rooms[0].name = "Ensuite".into();
        l.items.reverse();
    });
    record(&mut h, &mut states, |p| {
        let key = p
            .asset(
                vec![12, 144, 240],
                "tiles".into(),
                "image/png",
                "Owner",
                "Personal",
            )
            .unwrap();
        p.levels[0].blueprint = Some(Blueprint {
            asset: key.clone(),
            original: None,
            pdf: None,
            correction: None,
            origin: Point::ZERO,
            width: 5500.,
            opacity: 0.6,
        });
        p.levels[0].items[0].surface.texture = Some(key);
        let saved = p.levels[0].items[0].clone();
        p.remember(&saved).unwrap();
        p.swatches.push(Swatch {
            name: "Test".into(),
            category: "Tiles".into(),
            surface: saved.surface,
        });
        let id = p.id();
        p.levels[1].notes.push(Note {
            connection: None,
            code: None,
            style: Default::default(),
            hidden: false,
            id,
            pos: pt(200., 1200.),
            text: "Door width".into(),
            end: Some(pt(2000., 1200.)),
        });
    });
    record(&mut h, &mut states, |p| {
        p.assets.values_mut().next().unwrap().credit = "A. Author".into();
        p.custom[0].width += 7.;
        p.swatches[0].surface.repeat = Some([400., 400.]);
        p.levels[0].blueprint.as_mut().unwrap().opacity = 0.25;
        p.levels[1].shots.clear();
        p.levels[0].items[0].pos.x += 20.;
        p.levels[0].items.last_mut().unwrap().angle += 10.;
        p.levels[1].notes.clear();
    });
    h.mark_saved();
    record(&mut h, &mut states, |p| {
        p.add_level("Copy", 6700., Some(0)).unwrap();
    });
    record(&mut h, &mut states, |p| {
        p.levels.swap(0, 2);
    });
    record(&mut h, &mut states, |p| {
        p.levels.remove(1);
    });
    record(&mut h, &mut states, |p| {
        for l in &mut p.levels {
            l.blueprint = None;
            l.items.clear();
        }
        p.swatches.clear();
        p.custom.clear();
        p.remove_unused_assets();
    });
    record(&mut h, &mut states, |p| *p = Project::prototype());
    for _ in 0..3 {
        for i in (0..states.len() - 1).rev() {
            assert!(h.undo());
            assert_eq!(h.dirty(), i != 3);
            assert_state(&h, &states[i]);
        }
        assert!(!h.undo());
        for (i, p) in states.iter().enumerate().skip(1) {
            assert!(h.redo());
            assert_eq!(h.dirty(), i != 3);
            assert_eq!(h.undo_label(), format!("Edit {i}"));
            assert_state(&h, p);
        }
        assert!(!h.redo());
    }
    for i in [3, 0, 1, 6, 2, 7] {
        let last = h.project().clone();
        h.restore(i).unwrap();
        assert_state(&h, &states[i as usize]);
        assert!(h.undo());
        assert_state(&h, &last);
        assert!(h.redo());
    }
    assert!(h.restore(u64::MAX).is_err());
}

#[test]
fn amendment_covers_different_fields_but_never_mutates_a_save_or_an_undo_branch() {
    let original = Project::example();
    let mut h = History::new(original.clone());
    let mut p = original.clone();
    p.name = "Proposal".into();
    h.commit("Properties", p.clone()).unwrap();
    for i in 1..=15 {
        p.levels[0].items[0].width += 1.;
        p.levels[0].items[i % 4].angle = i as f64;
        h.amend("Properties", p.clone()).unwrap();
    }
    assert_eq!(h.revisions().count(), 2);
    let id = h.revision();
    let mut invalid = p.clone();
    invalid.levels.clear();
    assert!(h.amend("Properties", invalid).is_err());
    assert_eq!(id, h.revision());
    assert!(h.undo());
    assert_state(&h, &original);
    assert!(h.redo());
    assert_state(&h, &p);
    h.mark_saved();
    let mut q = p.clone();
    q.name.push('!');
    h.amend("Properties", q).unwrap();
    assert!(h.undo());
    assert!(!h.dirty());
    assert_state(&h, &p);
    let mut branch = p.clone();
    branch.imperial = !branch.imperial;
    h.amend("Properties", branch.clone()).unwrap();
    assert!(!h.redo());
    assert_state(&h, &branch);
    h.amend("Properties", p.clone()).unwrap();
    assert_eq!(h.revision(), id);
    assert!(!h.dirty());
    assert_state(&h, &p);
    assert!(h.undo());
    assert_state(&h, &original);
}

#[test]
fn sparse_edits_across_many_inserts_and_deletes_are_lossless() {
    let mut p = Project::stress(100);
    let mut h = History::new(p.clone());
    let mut hashes = vec![storage::fingerprint(&p).unwrap()];
    for n in 0..225 {
        let len = p.levels[0].items.len();
        let k = (n * 31 + 17) % len;
        match n % 6 {
            0 | 1 => {
                let item = make("stool", p.id(), pt(n as f64 * 7., 2300.)).unwrap();
                p.levels[0].items.insert(k, item);
            }
            2 => {
                p.levels[0].items.remove(k);
            }
            3 => {
                p.levels[0].items.swap(k, (k + 41) % len);
            }
            4 => {
                p.levels[0].items.rotate_left(20);
            }
            _ => {
                p.levels[0].items[k].name = format!("Piece {n}");
            }
        }
        h.commit("Rearrange", p.clone()).unwrap();
        hashes.push(storage::fingerprint(&p).unwrap());
    }
    for hash in hashes.iter().rev().skip(1) {
        assert!(h.undo());
        assert_eq!(&storage::fingerprint(h.project()).unwrap(), hash);
    }
    for hash in hashes.iter().skip(1) {
        assert!(h.redo());
        assert_eq!(&storage::fingerprint(h.project()).unwrap(), hash);
    }
}

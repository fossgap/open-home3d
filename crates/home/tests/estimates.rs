use home_model::{estimate::*, *};
use std::io::Cursor;
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.00001,
        "Expected {expected}, got {actual}"
    );
}
#[test]
fn grid_purchases_pool_tiles_round_packs_and_price_labour_on_net_area() {
    let mut p = Project::blank();
    let mut s = Surface::new([157, 182, 193], Finish::Tile);
    s.repeat = Some([600., 600.]);
    for a in [0., 2000.] {
        let mut r = Room::new(
            p.id(),
            format!("Room {a}"),
            rectangle(pt(a, 0.), pt(1000., 1000.), 0.).to_vec(),
        );
        r.surface = s.clone();
        p.levels[0].rooms.push(r);
    }
    let key = Work::Floor.key(&s);
    let initial = &p.estimate().materials[&key];
    assert_eq!(initial.rate.tile, [300., 300.]);
    assert_eq!(initial.pieces, Some(32));
    let rate = Rate {
        unit: Unit::Pack,
        price: 42.5,
        waste: 10.,
        labour: 18.,
        per_pack: 12,
        ..initial.rate.clone()
    };
    p.pricing.materials.insert(key.clone(), rate);
    p.pricing.tax = 20.;
    let e = p.estimate();
    let m = &e.materials[&key];
    assert_eq!(m.pieces, Some(36));
    assert_eq!(m.quantity, 3.);
    close(e.labour, 36.);
    close(e.material, 127.5);
    close(e.total(), 196.2);
    let bytes = storage::bytes(&p).unwrap();
    let loaded = storage::decode(Cursor::new(bytes)).unwrap();
    assert_eq!(p, loaded);
    let csv = exchange::shopping(&loaded);
    assert!(csv.contains(",Total,,,,196.20,Total"));
    assert_eq!(csv.matches(",Measurement,").count(), 2);
    assert_eq!(csv.matches(",Purchase,").count(), 1);
    p.pricing.materials.get_mut(&key).unwrap().count_cuts = false;
    let m = &p.estimate().materials[&key];
    assert_eq!(m.pieces, Some(25));
    assert_eq!(m.quantity, 3.);
}
#[test]
fn wall_faces_deduct_actual_openings_and_price_coats_without_multiplying_labour() {
    let mut p = Project::blank();
    let id = p.add_wall(0, Point::ZERO, pt(4000., 0.));
    let mut p = p
        .preview(
            0,
            &[Command::Open {
                height: None,
                sill: None,
                wall: id,
                kind: OpeningKind::Door,
                offset: 1400.,
                width: 1000.,
            }],
        )
        .unwrap();
    let w = &mut p.levels[0].walls[0];
    w.height = 2500.;
    w.end_height = 3000.;
    w.openings[0].height = 2000.;
    let paint = Surface::new([41, 39, 95], Finish::Matte);
    w.left = Some(paint.clone());
    let key = Work::Wall.key(&paint);
    p.paint_cost = 3.;
    p.pricing.materials.insert(
        key.clone(),
        Rate {
            unit: Unit::Tin,
            price: 21.,
            labour: 8.,
            coverage: 8.,
            waste: 10.,
            litres_per_tin: 2.,
            coats: 2,
            ..Default::default()
        },
    );
    let q = p.estimate();
    assert_eq!(q.materials.len(), 2);
    close(q.walls, 18.);
    let m = &q.materials[&key];
    close(m.litres.unwrap(), 2.475);
    close(m.labour, 72.);
    close(m.cost, 42.);
    close(q.total(), 42. + 27. + 72.);
    p.pricing.outside = false;
    assert_eq!(p.estimate().walls, 0.);
}
#[test]
fn room_assignment_sloped_ceilings_textures_hidden_items_and_old_files() {
    let mut p = Project::blank();
    p.room_rect(0, Point::ZERO, pt(4120., 3120.)).unwrap();
    let r = &mut p.levels[0].rooms[0];
    r.slope = 3000.;
    r.ceiling = Some(r.surface.clone());
    p.floor_cost = 5.;
    p.paint_cost = 1.;
    let legacy = serde_json::to_string(&p).unwrap();
    assert!(!legacy.contains("\"pricing\""));
    let mut p: Project = serde_json::from_str(&legacy).unwrap();
    p.pricing.outside = false;
    p.pricing.ceiling = 12.;
    let id = p.add_item(0, "chair", pt(500., 700.)).unwrap();
    p.levels[0].items[0].name = "=cmd, \"test\"".into();
    p.levels[0].layers[1].hidden = true;
    let e = p.estimate();
    close(e.floors, 12.);
    close(e.ceilings, 15.);
    close(e.walls, (4.12 + 3.12) * 2. * 2.65);
    close(e.furniture, p.levels[0].item(id).unwrap().price);
    assert!(exchange::shopping(&p).contains("\"'=cmd, \"\"test\"\"\""));
    assert!(
        e.materials
            .values()
            .flat_map(|m| &m.uses)
            .all(|u| u.room.is_some())
    );
    let mut a = Surface::new([100; 3], Finish::Tile);
    let b = a.clone();
    a.texture = Some("asset-one".into());
    assert_ne!(Work::Floor.key(&a), Work::Floor.key(&b));
    p.pricing.materials.insert(
        Work::Floor.key(&b),
        Rate {
            unit: Unit::Pack,
            per_pack: 0,
            ..Default::default()
        },
    );
    assert!(p.validate().is_err());
}
#[test]
fn curved_wall_surface_lengths_and_stair_holes_balance() {
    let mut p = Project::blank();
    p.add_wall(0, Point::ZERO, pt(4150., 0.));
    let w = &mut p.levels[0].walls[0];
    w.arc = 87.;
    let area = w.length() * w.height / 1e6;
    let e = p.estimate();
    let m = e.materials.values().next().unwrap();
    assert!(m.uses[0].area > m.uses[1].area);
    close(m.area, 2. * area);
    let mut town = Project::townhouse();
    let flights = town.stairways();
    let area = town.levels.iter().map(Level::area).sum::<f64>()
        - flights.iter().map(Stairway::opening_area).sum::<f64>();
    for r in town.levels.iter_mut().flat_map(|l| &mut l.rooms) {
        r.ceiling = Some(r.surface.clone());
        r.slope = 0.;
    }
    close(town.estimate().floors, area);
    close(town.estimate().ceilings, area);
}

#[test]
fn rotating_and_shifting_tiles_counts_the_real_edge_cuts_with_one_purchase_rate() {
    let mut p = Project::blank();
    let mut r = Room::new(
        p.id(),
        "Bath".into(),
        rectangle(pt(450., 300.), pt(900., 600.), 0.).to_vec(),
    );
    r.surface = Surface::new([185, 186, 172], Finish::Tile);
    r.surface.repeat = Some([900., 600.]);
    let key = Work::Floor.key(&r.surface);
    p.levels[0].rooms.push(r);
    let qty = |p: &Project| p.estimate().materials[&key].pieces.unwrap();
    assert_eq!(qty(&p), 4);
    let mut map = TextureMapping {
        angle: 90.,
        ..Default::default()
    };
    p.levels[0].rooms[0].surface.mapping = Some(map);
    assert_eq!(qty(&p), 6);
    map.angle = 0.;
    map.offset = [0.25, 0.25];
    p.levels[0].rooms[0].surface.mapping = Some(map);
    assert_eq!(qty(&p), 9);
    map.angle = 45.;
    p.levels[0].rooms[0].surface.mapping = Some(map);
    assert!(qty(&p) > 4);
    close(p.estimate().floors, 0.54);
}

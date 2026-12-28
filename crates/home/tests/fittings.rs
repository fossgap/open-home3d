use home_model::{exchange::*, scene::*, *};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

// One continuous concave face around a door and a moving, glazed leaf.
const MODEL: &str = "v 0 0 0
v 5 0 0
v 5 200 0
v 95 200 0
v 95 0 0
v 100 0 0
v 100 210 0
v 0 210 0
v 0 0 20
v 5 0 20
v 5 0 10
v 95 0 10
v 95 200 10
v 5 200 10
g frame
f 1 2 3 4 5 6 7 8
f 1 9 10 2
g sweethome3d_window_pane_on_hinge_1
f 11 12 13 14";
fn package(name: &str, manifest: &str, contents: &str) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in [(name, manifest), ("model.obj", contents)] {
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn collection(profile: Option<&str>) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sh3f");
    let props = format!(
        "name#1={}
model#1=/model.obj
width#1=100
depth#1=20
height#1=210
price#1=215.55
doorOrWindow#1=true
doorOrWindowWallThickness#1=10
doorOrWindowWallDistance#1=5
doorOrWindowSashXAxis#1=5
doorOrWindowSashYAxis#1=10
doorOrWindowSashWidth#1=90
doorOrWindowSashStartAngle#1=0
doorOrWindowSashEndAngle#1=-90
doorOrWindowCutOutShape#1={}",
        if profile.is_some() { "Window" } else { "Door" },
        profile.unwrap_or("M0,0 v1 h1 v-1 z")
    );
    std::fs::write(
        &path,
        package("PluginFurnitureCatalog.properties", &props, MODEL),
    )
    .unwrap();
    let imported = import_collection(&path).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    imported.project
}
fn fitted(profile: Option<&str>) -> (Project, Id) {
    let mut p = Project::blank();
    p.add_wall(0, Point::ZERO, pt(5000., 0.));
    p.import_catalogue(&collection(profile)).unwrap();
    let key = p.custom[0].library_key().to_string();
    let id = Command::Place {
        elevation: None,
        kind: key,
        at: pt(2500., -210.),
        angle: 0.,
    }
    .apply(&mut p, 0)
    .unwrap()
    .unwrap();
    assert!(p.levels[0].items.is_empty());
    p.validate().unwrap();
    (p, id)
}
#[test]
fn hinged_catalogue_fitting_moves_its_pane_and_saves_the_original_assets() {
    let (mut p, id) = fitted(None);
    assert_eq!(p.estimate().furniture, 215.55);
    assert!(exchange::shopping(&p).contains("215.55,Opening,"));
    let (w, o) = p.levels[0].opening(id).unwrap();
    assert_eq!(o.offset, 2500.);
    assert_eq!(o.mount().unwrap().rest, Some(0));
    assert!(!o.walkable());
    let fitted = o.fitted_piece(w).unwrap();
    assert_eq!(fitted.pos, pt(2500., 0.));
    assert_eq!(fitted.depth, 240.);
    let scene = Scene::build(&p, 0);
    let eye = glam::vec3(2.5, 1.3, -1.);
    let hits = |s: &Scene| {
        s.parts
            .iter()
            .filter(|part| part.intersect(eye, glam::Vec3::Z).is_some())
            .map(|part| part.role.is_glass())
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(&scene), vec![true]);
    assert!(!can_walk(&p.levels[0], pt(2500., 0.), 160.));
    let before = p.levels[0].clone();
    let op = Command::Fit {
        id,
        settings: Joinery {
            original: true,
            open: 100,
            ..o.joinery.clone()
        },
        flip: false,
    };
    op.apply(&mut p, 0).unwrap();
    let open = Scene::update(&p, 0, Some((before, scene)));
    assert!(hits(&open).is_empty());
    let pane = open.parts.iter().find(|p| p.role.is_glass()).unwrap();
    let (low, high) = pane.bounds();
    assert!(
        (low.x - 2.05).abs() < 0.0001 && (high.z - 0.90).abs() < 0.0001,
        "{low:?} {high:?}"
    );
    assert!(can_walk(&p.levels[0], pt(2500., 0.), 160.));
    p.custom.clear();
    assert_eq!(p.remove_unused_assets(), 0);
    assert_eq!(p.used_assets().len(), 1);
    let loaded = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    assert_eq!(p, loaded);
    let mut q = Project::blank();
    q.import_floor(&p, 0, 3000.).unwrap();
    assert_eq!(q.assets.len(), 1);
    assert!(q.levels[1].fittings().next().is_some());
    q.validate().unwrap();
    assert_eq!(Project::blank().import_catalogue(&q).unwrap(), 1);
    let key = p.assets.keys().next().unwrap().clone();
    p.assets.remove(&key);
    assert!(p.validate().is_err());
}
#[test]
fn imported_sash_keeps_its_drawn_sweep_when_the_panel_is_partly_open() {
    let (mut p, id) = fitted(None);
    let wall = &mut p.levels[0].walls[0];
    wall.openings[0].joinery.open = 50;
    let (wall, door) = p.levels[0].opening(id).unwrap();
    let leaf = door.plan_leaves(wall)[0];
    let path = leaf.trace();
    assert_eq!(leaf.panel(), leaf.at(0.5));
    assert_ne!(leaf.panel(), leaf.at(1.));
    assert_eq!(path.first(), Some(&leaf.at(0.)[1]));
    assert_eq!(path.last(), Some(&leaf.at(1.)[1]));
}

#[test]
fn curved_and_triangular_openings_share_the_mesh_and_takeoff() {
    for (path, area) in [
        ("M0,0 v1 h1 z", 0.5),
        (
            "M0,0.5 a0.5,0.5 0 1,0 1,0 a0.5,0.5 0 1,0 -1,0 z",
            std::f64::consts::FRAC_PI_4,
        ),
        (
            "M0,1 v-0.8 a0.5,0.2 0 1,1 1,0 v0.8 z",
            0.8 + 0.2 * std::f64::consts::FRAC_PI_4,
        ),
    ] {
        let (p, id) = fitted(Some(path));
        let (w, o) = p.levels[0].opening(id).unwrap();
        assert!((o.area() / 2_100_000. - area).abs() < 0.002);
        let price = p.estimate();
        assert!((price.walls - 2. * (5. * 2.65 - o.area() / 1e6)).abs() < 1e-6);
        let actual: f64 = wall_cells(w)
            .iter()
            .map(|c| (c.right - c.left) * (c.top[0] + c.top[1] - c.bottom - c.end_bottom) / 2.)
            .sum();
        assert!((actual + o.area() - w.length() * w.height).abs() < 0.02);
        let scene = Scene::build(&p, 0);
        let blocked = |x, y| {
            scene
                .parts
                .iter()
                .filter(|part| part.id == w.id)
                .any(|part| {
                    part.intersect(glam::vec3(x, y, -1.), glam::Vec3::Z)
                        .is_some()
                })
        };
        assert!(!blocked(2.44, 0.98));
        assert!(blocked(2.98, 2.095));
    }
}

#[test]
fn irregular_profiles_keep_the_source_and_reject_unbounded_or_ambiguous_data() {
    for shape in [
        "M0,0 L1,1 L1,0 L0,1 z",
        "M0,0 L1,1",
        "M0,0 L1e99,1 h1",
        "M0 0h1v1z M.1 .1h.1v.1z",
    ] {
        let file = tempfile::tempdir().unwrap();
        let path = file.path().join("fittings.sh3d");
        let text = format!(
            r#"<home>
          <wall xStart="0" xEnd="400" yStart="0" yEnd="0" thickness="10"/>
          <doorOrWindow name="Door" x="170" y="0" width="100" height="210" depth="20" wallThickness="0.5" wallDistance="0.25" model="model.obj" cutOutShape="{shape}">
          <sash xAxis="0.05" yAxis="0.5" width="0.9" startAngle="0" endAngle="-1.57079633"/>
          </doorOrWindow></home>"#
        );
        std::fs::write(&path, package("Home.xml", &text, MODEL)).unwrap();
        let result = import_sh3d(&path).unwrap();
        assert_eq!(result.warnings.len(), 1, "{shape} {:?}", result.warnings);
        assert!(result.warnings[0].contains("rectangular"));
        let w = &result.project.levels[0].walls[0];
        let o = &w.openings[0];
        assert_eq!(o.offset, 1700.);
        assert_eq!(o.fitted_piece(w).unwrap().depth, 200.);
        assert!(o.outline().is_empty());
        assert_eq!(o.leaves(w).len(), 1);
    }
}
#[test]
fn catalog_placement_respects_the_architecture_layer_and_rejects_an_overlap() {
    let (mut p, id) = fitted(None);
    let kind = p.custom[0].library_key().to_string();
    let place = |x| Command::Place {
        elevation: None,
        kind: kind.clone(),
        at: pt(x, 0.),
        angle: 180.,
    };
    p.levels[0].layers[1].locked = true;
    let q = p.preview(0, &[place(1000.)]).unwrap();
    let mut elevated = place(1000.);
    if let Command::Place { elevation, .. } = &mut elevated {
        *elevation = Some(750.);
    }
    assert!(p.preview(0, &[elevated]).is_err());
    let pieces = &q.levels[0].walls[0].openings;
    assert_eq!(pieces.len(), 2);
    assert!(pieces[1].flip && pieces[1].joinery.right);
    assert_eq!(pieces[0].id, id);
    assert!(p.preview(0, &[place(2500.)]).is_err());
    p.levels[0].layers[0].locked = true;
    assert!(p.preview(0, &[place(1000.)]).is_err());
    p.levels[0].layers[0].locked = false;
    p.levels[0].walls[0].locked = true;
    assert!(p.preview(0, &[place(1000.)]).is_err());
}

fn measured_home(walls: &str, items: &str) -> Migration {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("facade.sh3d");
    std::fs::write(
        &path,
        package("Home.xml", &format!("<home>{walls}{items}</home>"), MODEL),
    )
    .unwrap();
    import_sh3d(&path).unwrap()
}
fn solid_area(cells: &[Cell]) -> f64 {
    cells
        .iter()
        .map(|c| (c.right - c.left) * (c.top[0] + c.top[1] - c.bottom - c.end_bottom) / 2e6)
        .sum()
}

#[test]
fn the_source_center_depth_and_direction_survive_a_thick_wall_and_edit() {
    let m = measured_home(
        r#"<wall xStart="0" yStart="0" xEnd="500" yEnd="0" height="280" thickness="45"/>"#,
        r#"<doorOrWindow name="Door" x="202.5" y="12.2" width="95" height="218" depth="17.5" angle="3.15" wallThickness="0.5" wallDistance="0.25" model="model.obj"/>"#,
    );
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let mut p = m.project;
    let w = &p.levels[0].walls[0];
    let o = &w.openings[0];
    let original = o.fitted_piece(w).unwrap();
    assert!(original.pos.distance(pt(2025., 122.)) < 1e-6);
    assert!((original.depth - 175.).abs() < 1e-6);
    assert!((original.angle.to_radians() + std::f64::consts::PI - 3.15).abs() < 1e-7);
    let wall = w.id;
    p.move_wall(0, wall, pt(0., 250.), None).unwrap();
    let p = storage::decode(Cursor::new(storage::bytes(&p).unwrap())).unwrap();
    let w = &p.levels[0].walls[0];
    assert!(
        w.openings[0]
            .fitted_piece(w)
            .unwrap()
            .pos
            .distance(pt(2025., 372.))
            < 1e-6
    );
}

#[test]
fn spanning_fittings_cut_several_storeys_and_touching_walls_without_moving_or_charging_twice() {
    let m = measured_home(
        r#"<level id="a" elevation="0"/><level id="b" elevation="250"/>
        <wall level="a" xStart="0" yStart="0" xEnd="200" yEnd="0" height="250" thickness="12"/>
        <wall level="a" xStart="200" yStart="0" xEnd="500" yEnd="0" height="250" thickness="12"/>
        <wall level="b" xStart="500" yStart="0" xEnd="0" yEnd="0" height="250" thickness="12"/>"#,
        r#"<doorOrWindow name="Shop window" level="a" x="200" y="0" width="200" height="350" elevation="40" depth="12" model="model.obj" price="900"/>"#,
    );
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let p = m.project;
    let item = &p.levels[0].items[0];
    assert_eq!(item.pos, pt(2000., 0.));
    let lower = &p.levels[0];
    let upper = &p.levels[1];
    let a = p.through_cuts(lower);
    let b = p.through_cuts(upper);
    assert_eq!(a.cuts_for(item.id).count(), 2);
    assert_eq!(b.cuts_for(item.id).count(), 1);
    let scene = Scene::all_levels(&p);
    assert_eq!(scene.through_cuts().cuts_for(item.id).count(), 3);
    assert_eq!(
        b.plan_openings(upper.walls[0].id).next().unwrap().range(),
        (2000., 4000.)
    );
    assert!((solid_area(&a.cells(&lower.walls[0])) - 2.9).abs() < 1e-7);
    assert!((solid_area(&a.cells(&lower.walls[1])) - 5.4).abs() < 1e-7);
    assert!((solid_area(&b.cells(&upper.walls[0])) - 9.7).abs() < 1e-7);
    // Outside charges include the two sides of each 5 m run.
    assert!((p.estimate().walls - 36.).abs() < 1e-8);
    assert_eq!(p.estimate().furniture, 900.);
    let ray = glam::Vec3::Z;
    for (level, y) in [(0, 1700.), (1, 1100.)] {
        let scene = Scene::build(&p, level);
        let wall_hit = |x| {
            scene.parts.iter().any(|part| {
                part.id != item.id && part.intersect(xyz(pt(x, -1000.), y), ray).is_some()
            })
        };
        assert!(!wall_hit(1800.));
        assert!(wall_hit(3200.));
    }
    let q = p
        .preview(
            0,
            &[Command::Move {
                id: item.id,
                delta: pt(0., 1700.),
            }],
        )
        .unwrap();
    assert!((q.estimate().walls - 50.).abs() < 1e-8);
    let s = Scene::update(&q, 1, Some((upper.clone(), Scene::build(&p, 1))));
    assert!(
        s.parts
            .iter()
            .any(|part| part.intersect(xyz(pt(1800., -1000.), 1100.), ray).is_some())
    );
}

#[test]
fn sloped_wall_and_overlapping_panes_deduct_the_union_once() {
    let m = measured_home(
        r#"<wall xStart="0" yStart="0" xEnd="500" yEnd="0" height="0" heightAtEnd="500" thickness="12"/>"#,
        r#"<doorOrWindow name="Window" x="160" y="0" width="200" height="200" elevation="100" depth="12" model="model.obj"/>
           <doorOrWindow name="Window" x="240" y="0" width="200" height="200" elevation="100" depth="12" model="model.obj"/>"#,
    );
    let p = m.project;
    let l = &p.levels[0];
    assert_eq!(l.items.len(), 2);
    // y=x. The removed union is a 2x2 right triangle plus 0.4x2.
    let area = 12.5 - 2. - 0.8;
    assert!((solid_area(&l.through_cuts().cells(&l.walls[0])) - area).abs() < 1e-6);
    assert!((p.estimate().walls - 2. * area).abs() < 1e-6);
}

#[test]
fn passage_over_a_joint_and_high_glazing_share_plan_and_walking_geometry() {
    let m = measured_home(
        r#"<level id="a" elevation="0"/><level id="b" elevation="250"/>
        <wall level="a" xStart="0" yStart="0" xEnd="200" yEnd="0" height="250" thickness="12"/>
        <wall level="a" xStart="200" yStart="0" xEnd="500" yEnd="0" height="250" thickness="12"/>
        <wall level="b" xStart="500" yStart="0" xEnd="0" yEnd="0" height="250" thickness="12"/>"#,
        r#"<doorOrWindow name="Passage" level="a" x="200" y="0" width="160" height="450" depth="12"/>"#,
    );
    let mut p = m.project;
    let start = pt(2000., -600.);
    let delta = pt(0., 1200.);
    let lower = &p.levels[0];
    assert!(can_walk(lower, pt(2000., 0.), 160.));
    assert_eq!(walk(lower, start, delta), start + delta);
    assert!(!can_walk(lower, pt(1320., 0.), 160.));
    assert!(can_walk(lower, pt(1400., 0.), 160.));
    for level in 0..=1 {
        assert!(
            p.walk_levels(&[], level, start, delta)
                .1
                .distance(start + delta)
                < 1e-8
        );
    }
    let scene = Scene::all_levels(&p);
    let cuts = scene.through_cuts();
    for (w, range) in lower.walls.iter().zip([(1200., 2000.), (0., 800.)]) {
        let o = cuts.plan_openings(w.id).next().unwrap();
        assert_eq!(o.range(), range);
        assert_eq!(o.kind, OpeningKind::Passage);
    }
    p.levels[0].items[0].mount.as_mut().unwrap().kind = OpeningKind::Window;
    for level in 0..=1 {
        assert!(p.walk_levels(&[], level, start, delta).1.y < -160.);
    }
    let area = p.estimate().walls;
    p.levels[0].layers[1].hidden = true;
    assert_eq!(p.estimate().walls, area);
    for l in &p.levels {
        assert!(!p.through_cuts(l).affected(l.walls[0].id));
    }
}

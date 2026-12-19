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
        kind: kind.clone(),
        at: pt(x, 0.),
        angle: 180.,
    };
    p.levels[0].layers[1].locked = true;
    let q = p.preview(0, &[place(1000.)]).unwrap();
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

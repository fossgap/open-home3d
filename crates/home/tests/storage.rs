use home_model::{storage::*, *};
use std::io::{Cursor, Write};
#[test]
fn round_trip_and_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Design.oh3d");
    let mut p = Project::prototype();
    save_versioned(&file, &p).unwrap();
    let old = p.clone();
    p.move_wall(0, p.levels[0].walls[6].id, pt(250., 0.), None)
        .unwrap();
    save_versioned(&file, &p).unwrap();
    let opened = load(&file).unwrap();
    assert_eq!(opened, p);
    assert_eq!(opened.levels[0].area(), 21.);
    assert_eq!(load(&versions(&file)[0]).unwrap(), old);
    let mut other = p.clone();
    other.name = "Unsaved".into();
    save(&sidecar(&file, ".autosave"), &other).unwrap();
    assert_eq!(load(&sidecar(&file, ".autosave")).unwrap(), other);
    assert_eq!(load(&file).unwrap(), p);
}
#[test]
fn assets_are_embedded_and_validated() {
    let mut p = Project::example();
    let key = p
        .asset(
            vec![1, 2, 3, 4],
            "blue.png".into(),
            "image/png",
            "Owner",
            "Private",
        )
        .unwrap();
    p.levels[0].items[0].surface.texture = Some(key.clone());
    let data = bytes(&p).unwrap();
    let restored = decode(Cursor::new(&data)).unwrap();
    assert_eq!(restored, p);
    assert!(decode(Cursor::new(&data[..data.len() / 2])).is_err());
    p.assets.clear();
    assert!(bytes(&p).is_err());
}
fn from_metadata(value: &serde_json::Value) -> Result<Project> {
    let mut archive = zip::ZipWriter::new(Cursor::new(vec![]));
    archive
        .start_file("project.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(&serde_json::to_vec(value).unwrap())
        .unwrap();
    decode(archive.finish().unwrap())
}
#[test]
fn version_migration_and_missing_assets() {
    let p = Project::prototype();
    let mut metadata = serde_json::to_value(&p).unwrap();
    metadata["version"] = 0.into();
    metadata.as_object_mut().unwrap().remove("sun");
    assert_eq!(from_metadata(&metadata).unwrap(), p);
    metadata["version"] = 88.into();
    assert!(from_metadata(&metadata).is_err());
    metadata = serde_json::to_value(&p).unwrap();
    metadata["assets"][digest(b"absent")] = serde_json::json!({"media":"image/png","name":"Oak","source":"owner","license":"private","credit":"me"});
    assert!(from_metadata(&metadata).unwrap_err().contains("Missing"));
}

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

#[test]
fn stale_saves_and_corrupt_history_preserve_the_last_good_project() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("home.oh3d");
    let mut p = Project::prototype();
    save_versioned(&path, &p).unwrap();
    let initial = std::fs::read(&path).unwrap();
    let first = fingerprint(&p).unwrap();
    let mut second = p.clone();
    second.name = "Other window".into();
    save_checked(&path, &second, Some(&first)).unwrap();
    let copy = versions(&path).pop().unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), initial);
    p.name = "My other edit".into();
    let failure = save_checked(&path, &p, Some(&first)).unwrap_err();
    assert!(failure.contains("Save as"));
    assert_eq!(load(&path).unwrap(), second);
    // A no-op save of an identical design remains harmless.
    save_checked(&path, &second, Some(&first)).unwrap();
    let old_backup =
        sidecar(&path, ".history").join(format!("{}.oh3d", fingerprint(&second).unwrap()));
    std::fs::write(&old_backup, b"broken").unwrap();
    assert!(save_versioned(&path, &p).is_err());
    assert_eq!(load(&path).unwrap(), second);
    assert_eq!(std::fs::read(&old_backup).unwrap(), b"broken");
    std::fs::remove_file(&path).unwrap();
    assert!(save_checked(&path, &p, Some(&first)).is_err());
    assert!(!path.exists());
}

#[test]
#[cfg(unix)]
fn aliases_and_concurrent_save_attempts_are_detected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("home.oh3d");
    let alias = dir.path().join("library.oh3d");
    let symlink = dir.path().join("linked.oh3d");
    let mut p = Project::example();
    save_versioned(&path, &p).unwrap();
    std::fs::hard_link(&path, &alias).unwrap();
    std::os::unix::fs::symlink(&path, &symlink).unwrap();
    assert!(same_file(&alias, &path));
    assert!(same_file(&symlink, &path));
    let lock = std::fs::File::open(&path).unwrap();
    lock.try_lock().unwrap();
    p.name = "Edit".into();
    assert!(save_versioned(&path, &p).is_err());
    drop(lock);
    assert!(save_versioned(&symlink, &p).is_err());
    assert!(symlink.is_symlink());
    save_versioned(&path, &p).unwrap();
    assert_eq!(load(&path).unwrap(), p);
    assert_ne!(load(&alias).unwrap(), p);
}

#[test]
fn two_new_exports_never_clobber_each_other_even_with_the_same_path() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("walkthrough.html");
    let start = std::sync::Barrier::new(2);
    let winner = std::thread::scope(|scope| {
        let (start, dest) = (&start, &dest);
        let run = |content: &'static [u8]| {
            scope.spawn(move || {
                start.wait();
                write_output(dest, content, false).map(|()| content)
            })
        };
        let (a, b) = (run(b"Alder"), run(b"Willow"));
        let outcomes = [a.join().unwrap(), b.join().unwrap()];
        assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(
            outcomes
                .iter()
                .any(|r| r.as_ref().is_err_and(|e| e.contains("already exists")))
        );
        outcomes.into_iter().find_map(Result::ok).unwrap()
    });
    assert_eq!(std::fs::read(&dest).unwrap(), winner);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    write_output(&dest, b"revised", true).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"revised");
    let dest = dir.path().join("house.oh3d");
    let p = Project::duplex();
    create_project(&dest, &p, false).unwrap();
    assert!(create_project(&dest, &Project::example(), false).is_err());
    assert_eq!(load(&dest).unwrap(), p);
    assert!(versions(&dest).is_empty());
}

#[test]
fn original_release_migrates_on_edit_and_archives_the_unmodified_v1_home() {
    // Generated by the packaged x86-64 Open Home 3D 0.1.0, example --duplex.
    let bytes = include_bytes!("fixtures/willow-v1.oh3d");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Willow.oh3d");
    std::fs::write(&path, bytes).unwrap();
    let old = load(&path).unwrap();
    assert_eq!(old.version, FORMAT);
    assert_eq!(old.levels.len(), 2);
    assert_eq!(old.levels.iter().map(|l| l.items.len()).sum::<usize>(), 39);
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
    let mut data: serde_json::Value =
        serde_json::from_slice(&member(&mut archive, "project.json", JSON_LIMIT).unwrap()).unwrap();
    assert_eq!(data["version"], 1);
    data["version"] = FORMAT.into();
    // Compare the wire representations. Converting f32 camera coordinates
    // directly to a Value promotes them to f64 before decimal formatting.
    let encoded = serde_json::to_vec(&old).unwrap();
    assert_eq!(
        data,
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let rev = fingerprint(&old).unwrap();
    save_checked(&path, &old, Some(&rev)).unwrap();
    assert!(versions(&path).is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let mut current = old.clone();
    current.levels[1].name = "Suite".into();
    save_checked(&path, &current, Some(&rev)).unwrap();
    let copy = &versions(&path)[0];
    assert_eq!(std::fs::read(copy).unwrap(), bytes);
    assert_eq!(load(copy).unwrap(), old);
    let mut next = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let data: serde_json::Value =
        serde_json::from_slice(&member(&mut next, "project.json", JSON_LIMIT).unwrap()).unwrap();
    assert_eq!(data["version"], 2);
    assert_eq!(load(&path).unwrap(), current);
    assert!(save_checked(&path, &old, Some(&rev)).is_err());
}

#[test]
fn excessive_metadata_never_replaces_the_active_revision_or_the_last_valid_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.oh3d");
    let original = Project::blank();
    save(&path, &original).unwrap();
    let mut h = History::new(original.clone());
    let mut large = original.clone();
    for _ in 0..4200 {
        let id = large.id();
        large.levels[0].notes.push(Note {
            connection: None,
            code: None,
            style: Default::default(),
            hidden: false,
            id,
            pos: pt(id as f64, 150.),
            end: None,
            text: "x".repeat(4096),
        });
    }
    large.validate().unwrap();
    let size_error = h.commit("Many notes", large.clone()).unwrap_err();
    assert!(size_error.contains("too large"), "{size_error}");
    assert_eq!(h.project(), &original);
    assert!(!h.dirty());
    assert!(!h.can_undo());
    assert!(save(&path, &large).is_err());
    assert_eq!(load(&path).unwrap(), original);
    // Failed extensions of a gesture and failed edits after undo must
    // preserve both stacks, including the active saved revision.
    let mut ok = original.clone();
    ok.name = "Within the limit".into();
    h.commit("Properties", ok.clone()).unwrap();
    let revision = h.revision();
    assert!(h.amend("Properties", large.clone()).is_err());
    assert_eq!(h.revision(), revision);
    assert_eq!(h.project(), &ok);
    assert!(h.undo());
    assert!(h.commit("Replace", large.clone()).is_err());
    assert_eq!(h.project(), &original);
    assert!(h.redo());
    assert_eq!(h.project(), &ok);
    // Removing a block makes a compact manifest fit while a pretty printed
    // one is still too large. Check the exact encoded size.
    large.levels[0].notes.truncate(3960);
    assert!(serde_json::to_vec_pretty(&large).unwrap().len() > JSON_LIMIT);
    h.commit("Within budget", large.clone()).unwrap();
    save(&path, h.project()).unwrap();
    assert_eq!(load(&path).unwrap(), large);
}

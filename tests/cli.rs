use home_model::{assistant::Proposal, *};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command as App, Stdio};
fn app() -> App {
    App::new(env!("CARGO_BIN_EXE_open-home3d"))
}

#[test]
fn cli_examples_exports_and_atomic_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("two.oh3d");
    assert!(
        app()
            .arg("example")
            .arg(&file)
            .arg("--prototype")
            .status()
            .unwrap()
            .success()
    );
    assert!(
        !app()
            .arg("example")
            .arg(&file)
            .output()
            .unwrap()
            .status
            .success()
    );
    let original = storage::load(&file).unwrap();
    assert_eq!(original, Project::prototype());
    for name in [
        "plan.pdf",
        "model.glb",
        "elevation.svg",
        "room.gltf",
        "export.obj",
        "tour.html",
        "list.csv",
        "model.json",
        "plan.png",
    ] {
        let path = tmp.path().join(name);
        let result = app().arg("export").arg(&file).arg(&path).output().unwrap();
        assert!(
            result.status.success(),
            "{name} · {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(path.metadata().unwrap().len() > 40);
    }
    let proposal = app()
        .arg("suggest")
        .arg(&file)
        .arg("move id 8 east 250 mm")
        .output()
        .unwrap();
    assert!(
        proposal.status.success(),
        "{}",
        String::from_utf8_lossy(&proposal.stderr)
    );
    let edits = tmp.path().join("edits.json");
    std::fs::write(&edits, proposal.stdout).unwrap();
    let copy = tmp.path().join("after.oh3d");
    assert!(
        app()
            .arg("apply")
            .arg(&file)
            .arg(&edits)
            .arg(&copy)
            .status()
            .unwrap()
            .success()
    );
    let q = storage::load(&copy).unwrap();
    assert_eq!(q.levels[0].wall(8).unwrap().a.x, 4370.);
    assert_eq!(q.levels[0].area(), 21.);
    assert_eq!(storage::load(&file).unwrap(), original);
    let status = app().arg("check").arg(&copy).output().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&status.stdout).unwrap()["levels"][0]["area_m2"],
        21.
    );
}

#[test]
fn mcp_real_stdio_rejects_stale_untrusted_and_out_of_scope_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("home.oh3d");
    let p = Project::prototype();
    storage::save(&path, &p).unwrap();
    let revision = storage::fingerprint(&p).unwrap();
    let mut server = app()
        .arg("mcp")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut send = server.stdin.take().unwrap();
    writeln!(send, "{{malformed request").unwrap();
    let proposal =
        json!({"level":1,"commands":[{"op":"move","id":8,"delta":[250,0]}],"revision":revision});
    let call = |id: u32, name: &str, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    let mut stale = proposal.clone();
    stale["revision"] = "stale".into();
    let mut bad = proposal.clone();
    bad["commands"][0]["id"] = 999.into();
    for req in [
        call(0, "get_project", json!({})),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"editor-test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        call(3, "get_project", json!({"level":1})),
        call(4, "list_catalog", json!({})),
        call(5, "get_project", json!({"path":"some-other-home.oh3d"})),
        call(
            6,
            "suggest_design",
            json!({"request":"Furnish the living room","level":1}),
        ),
        call(7, "propose_edits", stale),
        call(8, "propose_edits", bad),
        call(9, "preview_edits", proposal.clone()),
        call(10, "proposal_status", json!({})),
        call(11, "propose_edits", proposal.clone()),
        call(12, "proposal_status", json!({})),
        call(13, "propose_edits", proposal),
        call(14, "apply", json!({})),
    ] {
        writeln!(send, "{req}").unwrap()
    }
    drop(send);
    let result = server.wait_with_output().unwrap();
    assert!(result.status.success());
    let stdout = String::from_utf8(result.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 16);
    assert_eq!(responses[0]["error"]["code"], -32700);
    let get = |idx: usize| &responses[idx + 1]["result"];
    let data = |idx| {
        serde_json::from_str::<Value>(get(idx)["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    assert_eq!(responses[1]["error"]["code"], -32002);
    assert_eq!(get(1)["protocolVersion"], "2025-11-25");
    assert_eq!(get(2)["tools"].as_array().unwrap().len(), 6);
    assert_eq!(data(3)["revision"], revision);
    assert_eq!(data(3)["estimate_eur"], p.estimate().total());
    assert_eq!(data(3)["floor"]["walls"].as_array().unwrap().len(), 7);
    assert_eq!(data(4)["entries"].as_array().unwrap().len(), CATALOG.len());
    assert!(data(6)["commands"].as_array().unwrap().len() > 2);
    for id in [5, 7, 8, 13, 14] {
        assert_eq!(get(id)["isError"], true)
    }
    assert_eq!(data(9)["pending_review"], false);
    assert_eq!(data(10)["state"], "none");
    assert_eq!(data(11)["pending_review"], true);
    assert_eq!(data(12)["state"], "waiting");
    let entry = Proposal::read(&path).unwrap().unwrap();
    let (_, preview) = entry.preview(&p).unwrap();
    assert_eq!(data(9)["estimate_eur"], preview.estimate().total());
    assert_eq!(preview.levels[0].wall(8).unwrap().a.x, 4370.);
    assert_eq!(storage::load(&path).unwrap(), p);
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 2);
}

#[test]
fn cli_render_includes_the_building_from_an_upstairs_view() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("house.oh3d");
    let p = Project::duplex();
    storage::save(&file, &p).unwrap();
    let output = tmp.path().join("view.png");
    let render = |args: &[&str]| {
        let cmd = app()
            .arg("render")
            .arg(&file)
            .arg(&output)
            .args(["--width", "160", "--samples", "1", "--force"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            cmd.status.success(),
            "{}",
            String::from_utf8_lossy(&cmd.stderr)
        );
        std::fs::read(&output).unwrap()
    };
    let missing = tmp.path().join("missing/house.png");
    let error = app()
        .arg("render")
        .arg(&file)
        .arg(&missing)
        .output()
        .unwrap();
    assert!(!error.status.success());
    assert!(String::from_utf8_lossy(&error.stderr).contains("Folder unavailable"));
    assert!(!missing.exists());
    let upstairs = render(&["--all", "--panorama", "--level", "2", "--shot", "1"]);
    assert_ne!(
        upstairs,
        render(&["--all", "--panorama", "--level", "1", "--shot", "1"])
    );
    let orbit = render(&["--all"]);
    assert_ne!(orbit, render(&[]));
    assert_ne!(orbit, render(&["--level", "2"]));
}

#[test]
fn cli_stair_report_is_one_based_optional_and_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rowan.oh3d");
    let project = Project::townhouse();
    storage::save(&path, &project).unwrap();
    let expected = std::fs::read(&path).unwrap();
    let read = |opts: &[&str]| {
        let r = app().arg("check").arg(&path).args(opts).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    let basic = read(&[]);
    let mut full = read(&["--walk"]);
    let access = full
        .as_object_mut()
        .unwrap()
        .remove("stair_access")
        .unwrap();
    assert_eq!(basic, full);
    assert_eq!(access.as_array().unwrap().len(), 2);
    for (n, item) in access.as_array().unwrap().iter().enumerate() {
        assert_eq!(item["lower"], n + 1);
        assert_eq!(item["upper"], n + 2);
        assert_eq!(item["measured"], false);
        assert!(item["blocked"].is_null());
    }
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    assert!(
        !app()
            .arg("check")
            .arg(&path)
            .arg("--invalid")
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn service_visibility_is_a_drawing_override_and_never_changes_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("diagram.oh3d");
    let mut p = Project::prototype();
    Command::Keynote {
        at: pt(1800., 1350.),
        code: "P".into(),
        text: "Power point".into(),
        color: None,
    }
    .apply(&mut p, 0)
    .unwrap();
    p.levels[0].services_hidden = true;
    storage::create_project(&file, &p, false).unwrap();
    let out = tmp.path().join("plan.svg");
    for flag in ["--services", "--no-services"] {
        let result = app()
            .arg("export")
            .arg(&file)
            .arg(&out)
            .args(["--paper", "a3", flag, "--force"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let content = std::fs::read_to_string(&out).unwrap();
        assert_eq!(content.contains("Power point"), flag == "--services");
    }
    let invalid = tmp.path().join("invalid.json");
    for args in [vec!["--services", "--no-services"], vec!["--services"]] {
        assert!(
            !app()
                .arg("export")
                .arg(&file)
                .arg(&invalid)
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(!invalid.exists());
    }
    assert_eq!(storage::load(&file).unwrap(), p);
}

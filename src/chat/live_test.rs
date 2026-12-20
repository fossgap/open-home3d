//! Opt-in exercise against a user-specified endpoint and a generated home.
//! No calls on ordinary test runs (including an unconfigured --ignored).
use super::*;

#[test]
#[ignore = "requires an explicitly configured provider, may use billable tokens"]
fn live_provider_revision() {
    if std::env::var("OH3D_TEST_PROVIDER").as_deref() != Ok("1") {
        return;
    }
    let profile = Profile {
        name: "Live test".into(),
        base_url: std::env::var("OH3D_AI_BASE_URL").expect("Specify the test server"),
        model: std::env::var("OH3D_AI_MODEL").expect("Specify a model with tool calling"),
        auth: if std::env::var_os("OH3D_AI_API_KEY").is_some() {
            config::Auth::Environment
        } else {
            config::Auth::None
        },
        ..Default::default()
    };
    let project = Project::example();
    let level = &project.levels[0];
    let room = level.rooms.iter().find(|r| r.name == "Bedroom").unwrap().id;
    let stop = AtomicBool::new(false);
    let send = |question: &str, history: &[Exchange], pending: &[Command]| {
        let request = Request {
            profile: &profile,
            key: None,
            project: &project,
            level: 0,
            selection: &[],
            history,
            question,
            pending,
            read_only: false,
            language: "English",
        };
        let mut streamed = String::new();
        let reply = ask(request, &stop, |event| match event {
            Progress::BeginReply => streamed.clear(),
            Progress::Text(piece) => streamed.push_str(&piece),
            Progress::Tool { name, error } => println!("Tool {name} accepted {}", error.is_none()),
        })
        .expect("Provider chat");
        assert!(!reply.text.trim().is_empty() && streamed == reply.text);
        println!(
            "{} tool calls, {} characters of summary",
            reply.calls,
            reply.text.chars().count()
        );
        (reply.text, reply.draft.expect("Missing preview").ready)
    };
    let first = "Using the project tools, rename the bedroom to Quiet studio and place one potted palm inside it. Keep all existing furniture. Stage both changes for review and summarize in one sentence.";
    let (answer, draft) = send(first, &[], &[]);
    let verify = |draft: &Project, name: &str| {
        let changed = &draft.levels[0];
        let r = changed.room(room).unwrap();
        assert_eq!(r.name, name);
        assert_eq!(changed.items.len(), level.items.len() + 1);
        assert!(level.items.iter().all(|i| changed.item(i.id) == Some(i)));
        assert!(
            changed
                .items
                .iter()
                .any(|i| level.item(i.id).is_none() && i.kind == "plant" && r.contains(i.pos))
        );
        assert_eq!(changed.walls, level.walls);
        assert_eq!(changed.notes, level.notes);
    };
    verify(&draft.draft, "Quiet studio");
    let history = [Exchange {
        question: first.into(),
        answer,
        outcome: "Preview awaiting approval.".into(),
    }];
    let (_, revised) = send(
        "Keep the pending palm exactly where you put it. Just change the proposed room name to Reading room instead. Summarize in one sentence.",
        &history,
        &draft.commands,
    );
    verify(&revised.draft, "Reading room");
    assert_eq!(draft.draft.levels[0].items, revised.draft.levels[0].items);
    assert_eq!(level.room(room).unwrap().name, "Bedroom");
    let mut editor = History::new(project.clone());
    editor.commit("Approve", revised.draft).unwrap();
    verify(editor.project(), "Reading room");
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
}

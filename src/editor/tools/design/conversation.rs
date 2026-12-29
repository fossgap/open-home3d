//! One conversation UI for all providers. A worker owns the only project
//! snapshot a model can operate on. Review is the editor's normal transaction.
use super::*;
use crate::chat::{
    self, Answer, Exchange, Progress, Request,
    config::{Profile, Secret},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
mod archive;
mod citations;
mod finishes;
mod images;
mod live;
mod piece;
mod settings;
use images::Picture;
use std::collections::VecDeque;
mod thread;
use settings::Settings;

pub(in crate::editor::tools) struct Task<T> {
    stop: Arc<AtomicBool>,
    receiver: Mutex<mpsc::Receiver<Result<T>>>,
}
impl<T: Send + 'static> Task<T> {
    pub(in crate::editor::tools) fn spawn(
        work: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        std::thread::Builder::new()
            .name("assistant".into())
            .spawn(move || {
                let _ = sender.send(work(&running));
            })
            .map_err(storage::err)?;
        Ok(Self {
            stop,
            receiver: Mutex::new(receiver),
        })
    }
    pub(in crate::editor::tools) fn poll(&mut self, ctx: &egui::Context) -> Option<Result<T>> {
        let receiver = self.receiver.get_mut().unwrap_or_else(|e| e.into_inner());
        match receiver.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("The assistant stopped unexpectedly. Try again.".into()))
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(32));
                None
            }
        }
    }
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// Price searches use the same selected profile and scoped session key as
// the Assistant. Never send a chat-only profile or a fallback from a broken
// configuration. The key is copied only when a batch is ready to start.
impl Panel {
    pub(in crate::editor::tools) fn price_profile(&mut self) -> Result<&Profile> {
        let settings = self.chat.settings.get_or_insert_with(Settings::default);
        if settings.needs_setup() || !settings.error.is_empty() || settings.editing() {
            return Err("Choose a model with web search and citations.".into());
        }
        let profile = settings.profile();
        if !profile.tools {
            return Err(chat::shopping::NO_TOOLS.into());
        }
        Ok(profile)
    }

    pub(in crate::editor::tools) fn price_model(&mut self, ui: &mut Ui, form: &mut bool) {
        let mut settings = self.chat.settings.take().unwrap_or_default();
        ui.add_enabled_ui(self.chat.pending.is_none(), |ui| {
            if *form {
                self.chat.draw_settings(ui, &mut settings);
                *form = settings.editing();
            } else if settings.editing() {
                *form = ui
                    .button(tr(if settings.needs_setup() {
                        "Connect a model"
                    } else {
                        "Provider settings"
                    }))
                    .clicked();
            } else {
                settings.header(ui);
                *form = settings.editing();
            }
        });
        self.chat.settings = Some(settings);
    }

    pub(in crate::editor::tools) fn price_key(&self) -> Option<Secret> {
        self.chat.settings.as_ref().and_then(Settings::key)
    }
}

struct Pending {
    task: Task<Answer>,
    updates: Arc<Mutex<Vec<Progress>>>,
    revision: u64,
    level: usize,
    selection: Vec<Id>,
}

#[derive(Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Status {
    #[default]
    Running,
    Answered,
    PendingReview,
    Superseded,
    Applied,
    Declined,
    Stopped,
    Failed(String),
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Turn {
    exchange: Exchange,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sources: Vec<chat::search::Source>,
    #[serde(skip)]
    searching: bool,
    #[serde(skip)]
    thumbnails: Vec<egui::TextureHandle>,
    incomplete: bool,
    status: Status,
    tools: Vec<(String, Option<String>)>,
    tokens: u64,
    read_only: bool,
}

#[derive(Default)]
struct Thread {
    id: u64,
    saved: Option<archive::Saved>,
    unsaved: bool,
    restoring: Option<Task<Vec<Turn>>>,
    entries: Vec<Turn>,
    text: String,
    images: Vec<Picture>,
    loading: VecDeque<Task<chat::Attachment>>,
    image_error: Option<String>,
    read_only: bool,
    // Loading a saved conversation can never grant web access.
    web_search: bool,
    browser: Browser,
    focus: bool,
    jump: bool,
}

#[derive(Default)]
struct Sessions {
    folder: Option<PathBuf>,
    warning: Option<&'static str>,
    threads: Vec<Thread>,
}

impl Sessions {
    fn new_chat(&mut self) {
        // egui remembers per-widget text undo across frames. Never share
        // composer IDs across homes, providers or deleted conversations.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.threads.push(Thread {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            focus: true,
            ..Default::default()
        });
    }
    fn current(&mut self) -> &mut Thread {
        if self.threads.is_empty() {
            self.new_chat();
        }
        self.threads.last_mut().unwrap()
    }
}

// Never forward a conversation to a different address, model or access mode.
type Scope = (String, String, String, bool);

#[derive(Default)]
pub(super) struct Chat {
    settings: Option<Settings>,
    image_view: Option<images::Preview>,
    chats: HashMap<Scope, Sessions>,
    fresh_profiles: std::collections::HashSet<String>,
    active: Option<Scope>,
    pending: Option<Pending>,
    frames: VecDeque<chat::Snapshot>,
    piece: Option<piece::Piece>,
    materials: finishes::Textures,
    hide_live: bool,
    details: bool,
    original: Option<Project>,
}
enum Action {
    None,
    Apply,
    Discard,
    Preview(Box<chat::Draft>),
}

impl Chat {
    fn session(&mut self) -> &mut Sessions {
        self.chats.entry(self.active.clone().unwrap()).or_default()
    }

    pub(super) fn reviewed(&mut self, apply: bool, count: usize) {
        self.piece = None;
        self.materials.clear();
        self.original = None;
        self.details = false;
        self.pending = None;
        let thread = self.session().current();
        if let Some(turn) = thread
            .entries
            .iter_mut()
            .rev()
            .find(|t| t.status == Status::PendingReview)
        {
            turn.status = if apply {
                Status::Applied
            } else {
                Status::Declined
            };
            turn.exchange.outcome = if apply {
                format!(
                    "User approved a preview of {count} edits. Read the current project before further changes."
                )
            } else {
                "Preview discarded. The design is unchanged.".into()
            };
        }
        thread.jump = true;
        thread.focus = false;
        self.session().save();
    }

    fn send(&mut self, editor: &Editor, settings: &Settings, review: bool) {
        let profile = settings.profile().clone();
        let key = settings.key();
        let thread = self.session().current();
        if thread.text.trim().is_empty() && !thread.images.is_empty() {
            thread.text = thread.image_prompt(&profile, review).into();
        }
        if thread.text.trim().is_empty()
            || thread.image_error.is_some()
            || !thread.loading.is_empty()
        {
            return;
        }
        let question = std::mem::take(&mut thread.text).trim().to_owned();
        let (images, thumbnails): (Vec<_>, Vec<_>) = thread
            .images
            .drain(..)
            .map(|p| (p.image, p.texture))
            .unzip();
        thread.image_error = None;
        let read_only = !review && thread.read_only;
        let web_search = thread.web_search;
        let history: Vec<_> = thread
            .entries
            .iter()
            .rev()
            .filter(|t| {
                !matches!(
                    t.status,
                    Status::Failed(_) | Status::Stopped | Status::Running
                )
            })
            .take(32)
            .map(|t| {
                // A follow-up can refer to an earlier citation. Keep only the
                // visible answer and its source list, never the lookup payload.
                let mut exchange = t.exchange.clone();
                if !t.sources.is_empty() {
                    exchange.answer = chat::search::with_sources(&exchange.answer, &t.sources);
                }
                exchange
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        thread.entries.push(Turn {
            thumbnails,
            exchange: Exchange {
                images: images.clone(),
                question: question.clone(),
                ..Default::default()
            },
            read_only,
            ..Default::default()
        });
        thread.jump = true;
        thread.focus = true;
        let project = editor.history.project().clone();
        let revision = editor.history.revision();
        let level = editor.level;
        let selection = editor.selection.clone();
        let selected = selection.clone();
        let commands = if review {
            editor.tools.design.commands.clone()
        } else {
            Vec::new()
        };
        let language = locale::language_name();
        let updates = Arc::new(Mutex::new(Vec::new()));
        let events = updates.clone();
        let result = Task::spawn(move |stop| {
            let request = Request {
                profile: &profile,
                key,
                project: &project,
                level,
                selection: &selected,
                web_search,
                history: &history,
                question: &question,
                images: &images,
                // The user can switch Live on or off mid-turn. Hidden results
                // stay private and only the latest can be redisplayed.
                live_preview: profile.tools && !read_only,
                pending: &commands,
                read_only,
                language,
            };
            chat::ask(request, stop, |event| {
                let mut queue = events.lock().unwrap_or_else(|e| e.into_inner());
                if matches!(event, Progress::Preview(_)) {
                    // A burst of calls must not retain an unbounded queue of homes.
                    let mut frames = 0;
                    if let Some(i) = queue.iter().rposition(|e| {
                        if matches!(e, Progress::Preview(_)) {
                            frames += 1;
                        }
                        frames >= 4
                    }) {
                        queue.remove(i);
                    }
                }
                if let Progress::Text(piece) = &event
                    && let Some(Progress::Text(last)) = queue.last_mut()
                {
                    last.push_str(piece);
                } else {
                    queue.push(event);
                }
            })
        });
        match result {
            Ok(task) => {
                self.pending = Some(Pending {
                    task,
                    level,
                    revision,
                    selection,
                    updates,
                })
            }
            Err(e) => thread.entries.last_mut().unwrap().status = Status::Failed(e),
        }
        self.session().save();
    }

    fn stop(&mut self) {
        if self.pending.take().is_some() {
            let thread = self.session().current();
            if let Some(turn) = thread.entries.last_mut() {
                turn.status = Status::Stopped;
            }
            thread.focus = true;
            thread.jump = true;
            self.session().save();
        }
    }

    fn collect(&mut self, editor: &Editor, ctx: &egui::Context) -> Option<chat::Draft> {
        let pending = self.pending.as_mut()?;
        let stale = editor.history.revision() != pending.revision
            || editor.level != pending.level
            || editor
                .tools
                .design
                .live_view
                .as_ref()
                .map_or(&editor.selection, |v| &v.selection)
                != &pending.selection;
        let ready = if stale {
            Some(Err(
                "The design or selection changed. Retry with the current view.".into(),
            ))
        } else {
            pending.task.poll(ctx)
        };
        let events =
            std::mem::take(&mut *pending.updates.lock().unwrap_or_else(|e| e.into_inner()));
        if ready.is_some() {
            self.pending = None;
        }
        let mut frames = Vec::new();
        let thread = self.session().current();
        let turn = thread.entries.last_mut()?;
        for event in events {
            match event {
                Progress::Preview(frame) => frames.push(*frame),
                Progress::BeginReply => turn.exchange.answer.clear(),
                Progress::Text(text) => turn.exchange.answer.push_str(&text),
                Progress::Searching => turn.searching = true,
                Progress::Tool { name, error } => {
                    turn.searching = false;
                    turn.tools.push((name, error));
                }
            }
        }
        let Some(ready) = ready else {
            self.frames.extend(frames);
            while self.frames.len() > 4 {
                self.frames.pop_front();
            }
            return None;
        };
        match ready {
            Ok(answer) => {
                turn.incomplete = answer.incomplete;
                turn.exchange.answer = if turn.incomplete {
                    locale::notice(&answer.text)
                } else {
                    answer.text
                };
                turn.tokens = answer.tokens;
                turn.sources = answer.sources;
                if let Some(draft) = answer.draft {
                    turn.exchange.outcome = format!(
                        "{} edits pending review. {}Use tools to inspect the draft.",
                        draft.ready.commands.len(),
                        if turn.incomplete {
                            "Incomplete, more work may be needed. "
                        } else {
                            ""
                        }
                    );
                    turn.status = Status::PendingReview;
                    for prior in thread
                        .entries
                        .iter_mut()
                        .rev()
                        .skip(1)
                        .filter(|t| t.status == Status::PendingReview)
                    {
                        prior.status = Status::Superseded;
                        prior.exchange.outcome = "Revised by a later preview.".into();
                    }
                    self.details = false;
                    self.session().save();
                    return Some(draft);
                }
                turn.status = Status::Answered;
                turn.exchange.outcome = "Answer only. No changes were made by this turn.".into();
            }
            Err(error) => {
                turn.exchange.answer.clear();
                turn.status = Status::Failed(error);
                thread.jump = true;
            }
        }
        self.session().save();
        None
    }
}

impl Editor {
    pub(in crate::editor) fn chat_needs_attention(&self) -> bool {
        let chat = &self.tools.design.chat;
        chat.pending.is_some()
            || chat
                .settings
                .as_ref()
                .is_some_and(Settings::has_pending_changes)
            || chat.chats.values().any(|sessions| {
                sessions.threads.iter().any(|t| {
                    t.unsaved
                        || !t.text.trim().is_empty()
                        || !t.images.is_empty()
                        || !t.loading.is_empty()
                })
            })
    }

    pub(in crate::editor) fn reset_project_tools(&mut self) {
        // Keep session credentials, drop conversations and cancel any job
        // before another project can reuse the same revision or selection.
        let settings = self.tools.design.chat.settings.take();
        self.tools = Tools::default();
        self.tools.design.chat.settings = settings;
    }
    pub(crate) fn chat_visible(&self) -> bool {
        if self.tools.live_chat() {
            return true;
        }
        if !self.previewing() {
            return self.side == Side::Assistant;
        }
        let panel = &self.tools.design;
        panel.review
            && panel.source == Source::Chat
            && panel.scheme.is_none()
            && panel.saved.is_none()
    }
    pub(super) fn chat_panel(&mut self, ui: &mut Ui, review: bool) {
        let mut chat = std::mem::take(&mut self.tools.design.chat);
        let mut settings = chat.settings.take().unwrap_or_default();
        if self.chat_file_open() || chat.image_view.is_some() {
            ui.disable();
        }
        let action = chat.draw(self, ui, &mut settings, review);
        self.sync_chat_preview(&mut chat, ui.ctx(), matches!(action, Action::Preview(_)));
        chat.settings = Some(settings);
        self.tools.design.chat = chat;
        match action {
            Action::None => (),
            Action::Apply => self.end_preview(true),
            Action::Discard => self.end_preview(false),
            Action::Preview(draft) => self.preview_chat_edits(*draft),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Deliver an already completed turn. The editor must still verify that
    // the preview belongs to the home, selection and revision on screen.
    fn ready_turn(editor: &Editor) -> (Chat, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        let ready = assistant::checked_preview(
            editor.history.project(),
            editor.level,
            vec![Command::Rename {
                id: 20,
                name: "Study".into(),
            }],
            &stop,
        )
        .unwrap();
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(Answer {
                sources: vec![],
                text: "Preview ready".into(),
                incomplete: false,
                draft: Some(chat::Draft { ready, plan: None }),
                tokens: 10,
                calls: 1,
            }))
            .unwrap();
        let mut chat = Chat {
            active: Some((
                "Example".into(),
                "https://example.invalid/v1".into(),
                "demo".into(),
                true,
            )),
            pending: Some(Pending {
                task: Task {
                    stop: stop.clone(),
                    receiver: Mutex::new(receiver),
                },
                updates: Arc::default(),
                revision: editor.history.revision(),
                level: editor.level,
                selection: editor.selection.clone(),
            }),
            ..Chat::default()
        };
        chat.session().current().entries.push(Turn::default());
        (chat, stop)
    }

    #[test]
    fn stale_replies_cannot_offer_a_preview() {
        let ctx = egui::Context::default();
        for change in ["floor", "selection", "revision"] {
            let mut editor = Editor::from_project(Project::example(), None);
            let (mut chat, stop) = ready_turn(&editor);
            match change {
                "floor" => editor.level += 1,
                "selection" => editor.selection.push(23),
                _ => {
                    let mut edited = editor.history.project().clone();
                    edited.name.push('!');
                    editor.history.commit("Rename", edited).unwrap();
                }
            }
            assert!(chat.collect(&editor, &ctx).is_none(), "{change}");
            assert!(stop.load(Ordering::Relaxed));
            assert!(matches!(
                chat.session().current().entries[0].status,
                Status::Failed(_)
            ));
            assert!(editor.draft.is_none());
        }
    }

    #[test]
    fn live_can_be_hidden_reopened_and_cancelled_even_after_a_selected_object_disappears() {
        let home = Project::example();
        let ctx = egui::Context::default();
        for revision in [false, true] {
            let mut editor = Editor::from_project(home.clone(), None);
            editor.selection = vec![23];
            if revision {
                let (mut original, _) = ready_turn(&editor);
                let draft = original.collect(&editor, &ctx).unwrap();
                editor.preview_chat_edits(draft);
            }
            let prior = editor.project().clone();
            let live = prior.preview(0, &[Command::Delete { id: 23 }]).unwrap();
            let (mut chat, stop) = ready_turn(&editor);
            chat.frames.push_back(chat::Snapshot {
                project: live.clone(),
                edits: 1,
            });
            for hidden in [false, true, false] {
                chat.hide_live = hidden;
                editor.sync_chat_preview(&mut chat, &ctx, false);
                assert_eq!(editor.project(), if hidden { &prior } else { &live });
                assert_eq!(editor.selection.contains(&23), hidden);
                assert_eq!(editor.tools.live_chat(), !hidden);
                assert_eq!(editor.history.project(), &home);
            }
            chat.stop();
            editor.sync_chat_preview(&mut chat, &ctx, false);
            assert!(stop.load(Ordering::Relaxed));
            assert_eq!(editor.project(), &prior);
            assert_eq!(editor.selection, [23]);
            assert_eq!(editor.previewing(), revision);
            assert!(!editor.history.can_undo());
            assert!(chat.frames.is_empty());
        }
    }

    #[test]
    fn stop_and_switching_homes_discard_queued_work() {
        let mut editor = Editor::from_project(Project::example(), None);
        let (mut chat, stop) = ready_turn(&editor);
        let thread_id = chat.session().current().id;
        chat.stop();
        assert!(stop.load(Ordering::Relaxed));
        assert!(chat.collect(&editor, &egui::Context::default()).is_none());
        assert!(chat.session().current().entries[0].status == Status::Stopped);
        let (next, next_stop) = ready_turn(&editor);
        editor.tools.design.chat = next;
        editor.reset_project_tools();
        assert!(next_stop.load(Ordering::Relaxed));
        assert!(editor.tools.design.chat.chats.is_empty());
        assert!(editor.tools.design.chat.pending.is_none());
        assert_ne!(Sessions::default().current().id, thread_id);
    }

    #[test]
    fn approval_and_discard_have_distinct_history_outcomes() {
        for apply in [false, true] {
            let original = Project::example();
            let mut editor = Editor::from_project(original.clone(), None);
            let (mut chat, _) = ready_turn(&editor);
            let draft = chat.collect(&editor, &egui::Context::default()).unwrap();
            editor.tools.design.chat = chat;
            editor.preview_chat_edits(draft);
            assert!(editor.history.project() == &original);
            assert!(editor.draft.is_some());
            editor.end_preview(apply);
            assert!(editor.draft.is_none());
            let status = &editor.tools.design.chat.session().current().entries[0].status;
            if apply {
                assert!(*status == Status::Applied);
                assert_eq!(
                    editor.history.project().levels[0].room(20).unwrap().name,
                    "Study"
                );
                assert!(editor.history.undo());
            } else {
                assert!(*status == Status::Declined);
            }
            assert!(!editor.history.can_undo());
            assert!(editor.history.project() == &original);
        }
    }
}

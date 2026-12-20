use super::*;
use assistant::{AdviceTurn, Answer, LocalModel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::JoinHandle;

#[derive(Default)]
pub(super) struct Coach {
    task: Option<Task>,
    advice: Option<Discussion>,
    installation: Option<Pack>,
}

struct Discussion {
    revision: u64,
    level: usize,
    selection: Option<Id>,
    turns: Vec<AdviceTurn>,
}
impl Discussion {
    fn push(&mut self, question: String, answer: String) {
        self.turns.push(AdviceTurn { question, answer });
        if self.turns.len() > AdviceTurn::HISTORY {
            self.turns.remove(0);
        }
    }
}

impl Coach {
    pub(super) fn continuing(
        &mut self,
        revision: u64,
        level: usize,
        selection: Option<Id>,
    ) -> bool {
        if self
            .advice
            .as_ref()
            .is_some_and(|d| d.revision != revision || d.level != level || d.selection != selection)
        {
            self.advice = None;
        }
        self.advice.is_some()
    }
}

struct Pack {
    progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
}
impl Drop for Pack {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
enum Reply {
    Design(Box<assistant::Suggestion>),
    Model(Answer),
}

struct Task {
    direct: bool,
    revision: u64,
    level: usize,
    selection: Option<Id>,
    request: String,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<Reply>>>,
}
impl Task {
    fn matches(&self, revision: u64, level: usize, selection: Option<Id>, request: &str) -> bool {
        revision == self.revision
            && level == self.level
            && selection == self.selection
            && request == self.request
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Reap the model subprocess. A pure search uses a private snapshot
        // and exits at the next cancellation check without blocking input.
        if !self.direct
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

impl Editor {
    pub(super) fn suggest(&mut self) {
        self.start_request(None)
    }
    fn start_request(&mut self, model: Option<(LocalModel, bool)>) {
        let direct = model.is_none();
        let project = self.history.project().clone();
        let selection = self.selection.first().copied();
        let level = self.level;
        let revision = self.history.revision();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&stop);
        let panel = &mut self.tools.design;
        let query = panel.request.clone();
        let request = query.clone();
        panel.problem.clear();
        let history = if matches!(model, Some((_, true)))
            && panel.coach.continuing(revision, level, selection)
        {
            panel.coach.advice.as_ref().unwrap().turns.clone()
        } else {
            panel.coach.advice = None;
            Vec::new()
        };
        match std::thread::Builder::new()
            .name("design-assistant".into())
            .spawn(move || match model {
                Some((model, true)) => model
                    .advise(&project, level, &query, selection, &history, &cancel)
                    .map(|s| Reply::Model(Answer::Advice(s))),
                Some((model, false)) => model
                    .infer(&project, level, &query, selection, false, &cancel)
                    .map(Reply::Model),
                None => assistant::prepare(&project, level, &query, 0, selection, &cancel)
                    .map(Box::new)
                    .map(Reply::Design),
            }) {
            Ok(worker) => {
                panel.coach.task = Some(Task {
                    direct,
                    revision,
                    level,
                    selection,
                    request,
                    stop,
                    worker: Some(worker),
                })
            }
            Err(e) => panel.problem = e.to_string(),
        }
    }

    pub(in crate::editor) fn install_language_model(
        &mut self,
        path: std::path::PathBuf,
    ) -> Result<()> {
        let progress = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let done = progress.clone();
        let stop = cancel.clone();
        let worker = std::thread::Builder::new()
            .name("assistant-model".into())
            .spawn(move || LocalModel::install_pack(&path, &done, &stop))
            .map_err(storage::err)?;
        let panel = &mut self.tools.design;
        panel.problem.clear();
        panel.coach.installation = Some(Pack {
            progress,
            cancel,
            worker: Some(worker),
        });
        Ok(())
    }
    fn model_installation(&mut self, ui: &mut Ui) -> bool {
        let panel = &mut self.tools.design;
        let Some(job) = &mut panel.coach.installation else {
            return false;
        };
        if job.worker.as_ref().is_some_and(|job| job.is_finished()) {
            let result = job
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Model installation stopped.".into()));
            panel.coach.installation = None;
            match result {
                Ok(()) => self.message(tr("Local language model ready.")),
                Err(message) => panel.problem = message,
            }
            return false;
        }
        let fraction = job.progress.load(Ordering::Relaxed) as f32 / LocalModel::PACK_BYTES as f32;
        ui.label(tr("Checking and installing the language model…"));
        ui.add(egui::ProgressBar::new(fraction).show_percentage());
        if ui.button(tr("Stop")).clicked() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(80));
        true
    }
    pub(super) fn model_controls(&mut self, ui: &mut Ui) {
        let installing = self.model_installation(ui);
        let panel = &mut self.tools.design;
        if let Some(task) = &panel.coach.task {
            // A stale task must not crowd out a new request or replace its preview.
            if !task.matches(
                self.history.revision(),
                self.level,
                self.selection.first().copied(),
                &panel.request,
            ) {
                panel.coach.task = None;
                panel.problem =
                    "The request or the home changed. Preview the changes again.".into();
                return;
            }
            if task.worker.as_ref().is_some_and(|job| !job.is_finished()) {
                let mut cancel = false;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Thinking locally…"));
                    cancel = ui.button(tr("Stop")).clicked();
                });
                if cancel {
                    panel.coach.task = None;
                }
                ui.ctx().request_repaint_after(Duration::from_millis(80));
                return;
            }
            let mut task = panel.coach.task.take().unwrap();
            let reply = task
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("The local model stopped.".into()));
            match reply {
                Ok(Reply::Design(ready)) => {
                    self.receive_request(*ready, task.selection);
                    return;
                }
                Ok(Reply::Model(Answer::Changes(edits))) => {
                    self.show_proposal(Ok(edits), Source::Suggestion);
                    return;
                }
                Ok(Reply::Model(Answer::Advice(text))) => {
                    let discussion = panel.coach.advice.get_or_insert_with(|| Discussion {
                        revision: task.revision,
                        level: task.level,
                        selection: task.selection,
                        turns: Vec::new(),
                    });
                    discussion.push(std::mem::take(&mut panel.request), text);
                }
                Err(e) => panel.problem = e,
            }
        }
        if installing {
            return;
        }
        let Some(model) = LocalModel::discover() else {
            ui.collapsing(tr("Local language model"),|ui|{
                ui.label(sub("For free-form requests and advice, install the optional offline model. See Assistant in the user guide."));
                match LocalModel::install_path(){
                    Ok(_)=>{
                        ui.label(sub("Qwen2.5 1.5B Instruct Q4_K_M · 1.12 GB. The verified model is copied to your local data folder."));
                        if ui.button(tr("Install from GGUF…")).clicked(){self.file(FileOp::AssistantModel);}
                    }
                    Err(reason)=>{ui.label(sub(tr(&reason)));}
                }
            });
            return;
        };
        let recent = panel.coach.advice.as_ref().and_then(|d| d.turns.last());
        let mut launch = None;
        ui.add_enabled_ui(!panel.request.trim().is_empty(), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(tr("Interpret"))
                    .on_hover_text(tr("Use the local language model to propose edits."))
                    .clicked()
                {
                    launch = Some(false);
                }
                if ui
                    .button(tr(if recent.is_some() {
                        "Follow up"
                    } else {
                        "Get advice"
                    }))
                    .on_hover_text(tr(if recent.is_some() {
                        "Ask about the last two replies. Edits use only your new request."
                    } else {
                        "Ask the model a question without editing."
                    }))
                    .clicked()
                {
                    launch = Some(true);
                }
            });
        });
        if let Some(turn) = recent {
            if ui
                .button(tr("Clear answer"))
                .on_hover_text(tr("Forget this conversation."))
                .clicked()
            {
                panel.coach.advice = None;
                return;
            }
            ui.add(egui::Label::new(sub(&turn.question)).truncate())
                .on_hover_text(&turn.question);
            note_box(ui, &turn.answer);
        }
        if let Some(advice) = launch {
            self.start_request(Some((model, advice)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_the_home_floor_or_selection_forgets_the_discussion() {
        for (revision, level, selection) in [
            (7, 1, Some(4)),
            (6, 0, Some(4)),
            (6, 1, None),
            (6, 1, Some(5)),
        ] {
            let mut discussion = Discussion {
                revision: 6,
                level: 1,
                selection: Some(4),
                turns: vec![],
            };
            for i in 0..4 {
                discussion.push(format!("Question {i}"), format!("Answer {i}"));
            }
            assert_eq!(discussion.turns.len(), 2);
            assert_eq!(discussion.turns[0].answer, "Answer 2");
            let mut coach = Coach {
                advice: Some(discussion),
                ..Default::default()
            };
            assert!(coach.continuing(6, 1, Some(4)));
            assert!(!coach.continuing(revision, level, selection));
            assert!(!coach.continuing(6, 1, Some(4)));
        }
    }

    #[test]
    fn revised_requests_are_invalidated_and_workers_are_stopped() {
        let stop = Arc::new(AtomicBool::new(false));
        let task = Task {
            direct: true,
            revision: 3,
            level: 2,
            selection: Some(12),
            request: "Paint it blue".into(),
            stop: stop.clone(),
            worker: None,
        };
        assert!(task.matches(3, 2, Some(12), "Paint it blue"));
        assert!(!task.matches(4, 2, Some(12), "Paint it blue"));
        assert!(!task.matches(3, 0, Some(12), "Paint it blue"));
        assert!(!task.matches(3, 2, Some(13), "Paint it blue"));
        assert!(!task.matches(3, 2, None, "Paint it blue"));
        assert!(!task.matches(3, 2, Some(12), "Paint it red"));
        drop(task);
        assert!(stop.load(Ordering::Relaxed));
    }
}

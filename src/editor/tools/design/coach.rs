use super::*;
use assistant::{Answer, LocalModel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::JoinHandle;

#[derive(Default)]
pub(super) struct Coach {
    task: Option<Task>,
    advice: String,
    installation: Option<Pack>,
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
        panel.coach.advice.clear();
        match std::thread::Builder::new()
            .name("design-assistant".into())
            .spawn(move || match model {
                Some((model, advice)) => model
                    .infer(&project, level, &query, selection, advice, &cancel)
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
                Ok(Reply::Model(Answer::Advice(text))) => panel.coach.advice = text,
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
                    .button(tr("Get advice"))
                    .on_hover_text(tr("Ask the model a question without editing."))
                    .clicked()
                {
                    launch = Some(true);
                }
            });
        });
        if !panel.coach.advice.is_empty() {
            note_box(ui, panel.coach.advice.clone());
            if ui.button(tr("Clear answer")).clicked() {
                panel.coach.advice.clear();
            }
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

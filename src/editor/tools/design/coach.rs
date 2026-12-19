use super::*;
use assistant::{Answer, LocalModel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

#[derive(Default)]
pub(super) struct Coach {
    task: Option<Task>,
    advice: String,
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

    pub(super) fn model_controls(&mut self, ui: &mut Ui) {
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
        let Some(model) = LocalModel::discover() else {
            ui.collapsing(tr("Local language model"),|ui|{
                ui.label(sub("For free-form requests and advice, install the optional offline model. See Assistant in the user guide."));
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

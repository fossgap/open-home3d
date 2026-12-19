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

struct Task {
    revision: u64,
    level: usize,
    selection: Option<Id>,
    request: String,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<Answer>>>,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Editor {
    fn ask_local(&mut self, model: LocalModel, advice: bool) {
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
            .name("local-advice".into())
            .spawn(move || model.infer(&project, level, &query, selection, advice, &cancel))
        {
            Ok(worker) => {
                panel.coach.task = Some(Task {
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
            if self.history.revision() != task.revision
                || task.level != self.level
                || task.selection != self.selection.first().copied()
                || task.request != panel.request
            {
                panel.problem = "The request or the home changed. Run the model again.".into();
                return;
            }
            match reply {
                Ok(Answer::Changes(edits)) => {
                    self.show_proposal(Ok(edits), Source::Suggestion);
                    return;
                }
                Ok(Answer::Advice(text)) => panel.coach.advice = text,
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
            self.ask_local(model, advice);
        }
    }
}

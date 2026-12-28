use super::*;

// A large atomic tool result can contain several validated stages. Coalesce
// bursts for the renderer. The model and the final review never wait on this.
const FRAME: Duration = Duration::from_millis(150);

impl Editor {
    pub(super) fn sync_chat_preview(
        &mut self,
        chat: &mut Chat,
        ctx: &egui::Context,
        handing_off: bool,
    ) {
        if chat.pending.is_none() || chat.hide_live {
            if chat.pending.is_none() {
                chat.frames.clear();
            } else {
                // A hidden preview can resume at the most recent validated
                // edit without another request or replaying the old stages.
                chat.frames.drain(..chat.frames.len().saturating_sub(1));
            }
            if let Some(saved) = self.tools.design.live_view.take() {
                if chat.pending.is_some()
                    && chat.frames.is_empty()
                    && let Some(project) = self.draft.take()
                {
                    chat.frames.push_back(chat::Snapshot {
                        project,
                        edits: saved.edits,
                    });
                }
                self.draft = saved.draft;
                self.selection = saved.selection;
                self.plan = saved.plan;
                // show_ready immediately takes over both views on success.
                if !handing_off {
                    self.refresh();
                }
                ctx.request_repaint();
            }
            return;
        }
        if chat.frames.is_empty() {
            return;
        }
        if let Some(view) = &self.tools.design.live_view {
            let since = view.shown.elapsed();
            if since < FRAME {
                ctx.request_repaint_after(FRAME - since);
                return;
            }
        } else {
            if !self.tools.design.review {
                self.set_tool(Tool::Select);
            }
            self.tools.design.live_view = Some(LiveView {
                draft: self.draft.take(),
                selection: self.selection.clone(),
                plan: std::mem::take(&mut self.plan),
                edits: 0,
                shown: Instant::now(),
            });
        }
        let frame = chat.frames.pop_front().unwrap();
        let view = self.tools.design.live_view.as_mut().unwrap();
        view.edits = frame.edits;
        view.shown = Instant::now();
        self.selection.clone_from(&view.selection);
        self.draft = Some(frame.project);
        self.plan.refit_preview();
        self.refresh();
        ctx.request_repaint();
    }
}

//! Desktop development mode watches an explicit reload signal, never arbitrary packages.
use super::*;
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
pub(super) struct Watch {
    last: Option<SystemTime>,
    next: Option<Instant>,
    pending: Option<std::sync::mpsc::Receiver<Option<SystemTime>>>,
}
impl Workbench {
    pub(super) fn poll_plugin_reload(&mut self, ctx: &egui::Context) {
        let Some(signal) = std::env::var_os("PHISTUDIO_PLUGIN_RELOAD") else {
            return;
        };
        if self.plugins.busy() || self.modal_open_except_projects() {
            return;
        }
        let watch = &mut self.plugins.watch;
        ctx.request_repaint_after(Duration::from_millis(500));
        if let Some(rx) = &watch.pending {
            let stamp = match rx.try_recv() {
                Ok(stamp) => stamp,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => None,
            };
            watch.pending = None;
            if let Some(stamp) = stamp
                && watch.last.replace(stamp).is_some_and(|last| last != stamp)
            {
                self.plugins.settings.clear();
                self.plugin_action(Action::Reload);
                return;
            }
        }
        let now = Instant::now();
        if watch.next.is_some_and(|next| next > now) {
            return;
        }
        watch.next = Some(now + Duration::from_secs(1));
        let (tx, rx) = std::sync::mpsc::channel();
        watch.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(std::fs::metadata(signal).and_then(|m| m.modified()).ok());
        });
    }
}

//! Scratchpad windows: showing, hiding and closing them.

use super::*;

impl<B: Backend> Manager<B> {
    pub(super) fn is_scratchpad_app(&self, app: &str) -> bool {
        self.config
            .scratchpads
            .iter()
            .any(|(_, a, _)| app_matches(a, app))
    }

    /// Shows a window of a scratchpad just started. Returns whether it was
    /// one.
    pub(super) fn show_started_scratchpad(&mut self, info: &WindowInfo) -> bool {
        let Some(name) = self.scratch_starting.clone() else {
            return false;
        };
        let Some((_, _, grid)) = self
            .config
            .scratchpads
            .iter()
            .find(|(n, a, _)| *n == name && app_matches(a, &info.app))
            .cloned()
        else {
            return false;
        };
        self.scratch_starting = None;
        self.scratch_windows.insert(name, info.id);
        self.frames.insert(info.id, info.frame);
        self.show_scratchpad(info.id, grid);
        true
    }

    /// Brings a scratchpad's window here, floating at `grid`, in focus.
    pub(super) fn show_scratchpad(&mut self, win: WinId, grid: [u32; 6]) {
        self.scratch_closing = None;
        let focused = self.backend.focused_window().filter(|f| *f != win);
        if focused.is_some() {
            self.scratch_before = focused;
        }
        self.backend.set_app_hidden(win, false);
        if self.tree.contains(win) {
            self.remove_from_space(self.active_space, win);
            self.relayout();
        }
        let here = self.current_space();
        if self.backend.window_spaces(&[win]).get(&win) != Some(&here)
            && !self.backend.place_on_space(win, here)
        {
            warn!("could not bring window {win} to this Space");
        }
        let frame = self.inner_area().grid_cell(grid);
        let was = self.frames.get(&win).copied().unwrap_or(frame);
        self.floating.insert(win);
        self.mover.halt(win);
        self.backend.update_frame(win, frame, was);
        self.frames.insert(win, frame);
        self.keep_focus(win);
    }

    /// A scratchpad is for the Space it was called to: after a switch, one
    /// left behind goes away, however it came to be out. Call with `stack`
    /// up to date.
    pub(super) fn close_scratchpads_left_behind(&mut self, shown: &[u64]) {
        let first = self.scratch_spaces.is_empty();
        if self.scratch_spaces == shown {
            return;
        }
        self.scratch_spaces = shown.to_vec();
        if first {
            return;
        }
        for (name, app, _) in self.config.scratchpads.clone() {
            if let Some(win) = self.scratchpad_window(&name, &app)
                && !self.stack.contains(&win)
            {
                self.scratch_before = None;
                // Focusing it again would bring it back.
                self.holding_focus = self.holding_focus.filter(|(w, _, _)| *w != win);
                // Hiding an app hands focus to the one before it, and macOS
                // goes after that one, maybe back to where this was. So
                // focus goes somewhere here first.
                let here = self
                    .focused
                    .into_iter()
                    .chain(self.tree.windows().into_iter().rev())
                    .find(|w| *w != win && self.stack.contains(w));
                if let Some(here) = here {
                    self.focused = Some(here);
                    self.backend.focus(here);
                }
                let by = std::time::Instant::now() + SCRATCH_CLOSE_WAIT;
                self.scratch_closing = Some((win, by));
            }
        }
    }

    /// Hides a scratchpad left behind, when that takes no focus from it.
    pub(super) fn finish_closing_scratchpad(&mut self) {
        let Some((win, by)) = self.scratch_closing else {
            return;
        };
        if self.backend.focused_window() != Some(win) || std::time::Instant::now() >= by {
            self.scratch_closing = None;
            self.backend.set_app_hidden(win, true);
        }
    }

    /// Puts a scratchpad's window out of sight, focus back where it was.
    pub(super) fn hide_scratchpad(&mut self, win: WinId) {
        self.holding_focus = None;
        let before = self.scratch_before.take();
        if let Some(before) = before.filter(|b| self.stack.contains(b)) {
            self.focused = Some(before);
            self.backend.focus(before);
        }
        self.backend.set_app_hidden(win, true);
    }

    /// The window of the scratchpad running as `app`, if there is one.
    pub(super) fn scratchpad_window(&self, name: &str, app: &str) -> Option<WinId> {
        let known = self.scratch_windows.get(name).copied();
        known.filter(|w| self.apps.contains_key(w)).or_else(|| {
            let mut windows: Vec<WinId> = self
                .apps
                .iter()
                .filter(|(_, a)| app_matches(app, a))
                .map(|(w, _)| *w)
                .collect();
            windows.sort_unstable();
            windows.first().copied()
        })
    }
}

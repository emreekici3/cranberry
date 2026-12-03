//! The pointer: focus follows mouse, holding focus, the window border.

use super::*;

impl<B: Backend> Manager<B> {
    /// Follows the mouse. Call this every frame: it is cheap while the button
    /// is up. Moving a tiled window by its title bar highlights the window
    /// under the pointer, and dropping it there swaps the two. Resizing a
    /// window moves the split borders when the button is released.
    pub fn track_pointer(&mut self) {
        if self.config.mouse_modifier != self.mouse_modifier {
            self.mouse_modifier = self.config.mouse_modifier;
            self.backend.set_mouse_modifier(self.mouse_modifier);
        }
        let gesture = self.backend.mouse_gesture();
        let pressed = gesture.filter(|_| self.gesture_was.is_none());
        self.gesture_was = gesture;
        if let Drag::Gesture(grab) = self.drag {
            if gesture == Some(grab.button) && self.grab_is_valid(&grab) {
                self.gesture_moved(grab);
            } else {
                self.gesture_ended(grab);
            }
            self.mouse_was_down = self.backend.mouse_down();
            return;
        }
        // A gesture's click is swallowed, but the button state can still
        // have been read as a plain click first; the gesture wins.
        let plain = matches!(self.drag, Drag::None | Drag::Pressed(_) | Drag::Other);
        if let Some(button) = pressed.filter(|_| plain) {
            self.drag = Drag::None;
            self.gesture_started(button);
            if matches!(self.drag, Drag::Gesture(_)) {
                self.mouse_was_down = self.backend.mouse_down();
                return;
            }
        }
        let down = self.backend.mouse_down();
        let was_down = std::mem::replace(&mut self.mouse_was_down, down);
        match (was_down, down) {
            (false, true) => self.press(),
            (true, true) => self.dragging(),
            (true, false) => self.release(),
            (false, false) => {
                if self.config.focus_follows_mouse && gesture.is_none() {
                    self.follow_mouse();
                }
            }
        }
    }

    /// Focus follows mouse: focuses the window the pointer came to rest on.
    /// Only a moving pointer counts, so a window sliding under a still one
    /// (opened, closed, swapped) does not take the focus.
    pub(super) fn follow_mouse(&mut self) {
        let Some((x, y)) = self.backend.cursor() else {
            return;
        };
        let moved = self.last_cursor.is_some_and(|last| last != (x, y));
        self.last_cursor = Some((x, y));
        let under = self.window_under(x, y);
        if under != self.under {
            self.under = under;
            self.hover = under.filter(|_| moved).map(|w| (w, self.clock));
        }
        let Some((win, since)) = self.hover else {
            return;
        };
        let tiled = self.tiled_space_of(win).is_some();
        // Focusing raises, so a tiled window would bury a floating one in
        // front of it: only for a pointer that stays, not one passing by.
        let buried = if tiled {
            let frame = self.frames.get(&win).copied().unwrap_or_default();
            self.stack
                .iter()
                .take_while(|id| **id != win)
                .filter(|id| self.manageable.contains(id) && !self.is_tiled_anywhere(**id))
                .find(|id| self.frames.get(id).is_some_and(|f| f.intersects(&frame)))
        } else {
            None
        };
        let delay = if buried.is_some() {
            FOCUS_OVER_FLOAT_DELAY
        } else {
            FOCUS_FOLLOWS_MOUSE_DELAY
        };
        if self.clock - since < delay {
            return;
        }
        self.hover = None;
        if self.reported_focus == Some(win) {
            return;
        }
        if let Some(float) = buried {
            debug!("focus follows mouse: window {win} goes over floating window {float}");
        }
        // Focusing raises, and Mission Control would show the windows in
        // their new order: two of the same frame swap places.
        if self.backend.overview_open() {
            debug!("focus follows mouse: Mission Control is open");
            return;
        }
        // Spotlight and the like close when they lose the keyboard.
        if self.backend.panel_has_focus() {
            debug!("focus follows mouse: a panel has the keyboard; leaving it");
            return;
        }
        // Menus and popovers are not in the window list; focus would close them.
        if self.backend.covered_at(x, y) {
            debug!("focus follows mouse: window {win} is behind a menu");
            return;
        }
        // The window list is from the last look; a pop-up may have opened
        // over the window since. Wait for the next look to say what it is.
        if let Some(front) = self.backend.front_window_at(x, y)
            && front != win
            && !self.looked_through(front)
        {
            debug!("focus follows mouse: window {front} is in front of window {win}; waiting");
            self.hover = Some((win, self.clock));
            return;
        }
        debug!("focus follows mouse: window {win}");
        self.backend.focus(win);
        if tiled && self.bring_display_of(win) {
            self.focused = Some(win);
        }
    }

    /// The frontmost window cberry manages at a point, from the last poll.
    /// Helper windows that only look like windows are looked through, but
    /// not those of the app with the focus: its pop-ups, overlays and
    /// panels are what the user is working with, so none behind them.
    pub(super) fn window_under(&self, x: f32, y: f32) -> Option<WinId> {
        let id = self
            .stack
            .iter()
            .copied()
            .filter(|id| self.frames.get(id).is_some_and(|f| f.contains_point(x, y)))
            .find(|id| !self.looked_through(*id))?;
        (self.manageable.contains(&id) || self.is_tiled_anywhere(id)).then_some(id)
    }

    /// Whether the pointer looks through a window to the one behind: a
    /// helper window from the last poll, of an app without the focus.
    pub(super) fn looked_through(&self, id: WinId) -> bool {
        if !self.stack.contains(&id) || self.manageable.contains(&id) || self.is_tiled_anywhere(id)
        {
            return false;
        }
        let focused_app = self.reported_focus.and_then(|w| self.apps.get(&w));
        focused_app.is_none() || self.apps.get(&id) != focused_app
    }

    /// Mouse follows focus: puts the pointer in the middle of `win`'s slot,
    /// unless it is already on it.
    pub(super) fn warp_to(&mut self, win: WinId) {
        if !self.config.mouse_follows_focus {
            return;
        }
        let Some((_, rect)) = self.all_targets().into_iter().find(|(id, _)| *id == win) else {
            return;
        };
        if self
            .backend
            .cursor()
            .is_some_and(|(x, y)| rect.contains_point(x, y))
        {
            return;
        }
        let (x, y) = rect.center();
        self.backend.warp_cursor(x, y);
        // The pointer did not travel there: nothing for focus follows mouse.
        self.last_cursor = Some((x, y));
        self.under = Some(win);
        self.hover = None;
    }

    /// Lets the platform UI process its events; call once per frame.
    pub fn pump(&mut self) {
        self.hold_focus();
        self.finish_closing_scratchpad();
        self.update_border();
        self.backend.pump();
    }

    /// Focuses a window on a Space just switched to.
    pub(super) fn keep_focus(&mut self, win: WinId) {
        self.focused = Some(win);
        self.backend.focus(win);
        let now = std::time::Instant::now();
        self.holding_focus = Some((win, now + HOLD_FOCUS, now + HOLD_FOCUS_RETRY));
    }

    /// Takes focus back for the window it belongs to, for as long as macOS
    /// may still hand it elsewhere.
    pub(super) fn hold_focus(&mut self) {
        let Some((win, until, next)) = self.holding_focus else {
            return;
        };
        let now = std::time::Instant::now();
        if now >= until {
            self.holding_focus = None;
        } else if now >= next {
            self.holding_focus = Some((win, until, now + HOLD_FOCUS_RETRY));
            if self.backend.focused_window() != Some(win) {
                self.backend.focus(win);
            }
        }
    }

    /// Where the ring goes this frame: around the focused window, wherever
    /// that is, moving with it.
    pub(super) fn wanted_border(&mut self) -> Option<Border> {
        self.border_tracking = false;
        // Its window slides away with the Space; the ring would not.
        if !self.config.border || self.backend.space_swiping() {
            return None;
        }
        let id = self
            .reported_focus
            .filter(|id| self.stack.contains(id) && self.movable.contains(id))?;
        // A window dragged by its title bar tells nobody where it is going.
        let dragged = self.backend.mouse_down() && !matches!(self.drag, Drag::Gesture(_));
        if !dragged {
            self.check_frame(id);
        }
        let frame = self.frames.get(&id).copied()?;
        let live = dragged.then(|| self.backend.server_frame(id)).flatten();
        self.border_tracking = live.is_some();
        // The window server's idea of a frame can differ a little from the
        // one the window was last seen at, so only what changed since the
        // press counts: a click moves nothing.
        // `frames` catches up during a drag, so all counts from the press.
        let press = match (live, self.border_press) {
            (Some(_), Some(press)) if press.0 == id => Some(press),
            (Some(now), _) => Some((id, now, frame)),
            _ => None,
        };
        self.border_press = press;
        let rect = match live.zip(press) {
            Some((now, (_, start, frame))) => Rect::new(
                frame.x + now.x - start.x,
                frame.y + now.y - start.y,
                frame.w + now.w - start.w,
                frame.h + now.h - start.h,
            ),
            None => frame,
        };
        Some(Border {
            rect,
            window: id,
            color: self.config.border_color,
            width: self.config.border_width,
            radius: self
                .config
                .border_radius_for(self.apps.get(&id).map_or("", String::as_str)),
        })
    }

    /// Reads again where a window is, now and then, when nothing of
    /// cberry's moves it. A Space seen while it slid gives frames that are
    /// off by how far it had come, and nothing says so when it stops.
    pub(super) fn check_frame(&mut self, id: WinId) {
        let now = std::time::Instant::now();
        if self
            .frame_checked
            .is_some_and(|at| now.duration_since(at) < FRAME_CHECK)
            || self.mover.in_motion(id)
            || self.backend.space_swiping()
        {
            return;
        }
        self.frame_checked = Some(now);
        let Some(seen) = self.backend.window_frame(id) else {
            return;
        };
        let known = self.frames.get(&id).copied();
        let off = |a: i32, b: i32| (a - b).abs() > FRAME_SLACK;
        if known.is_some_and(|k| {
            off(k.x, seen.x) || off(k.y, seen.y) || off(k.w, seen.w) || off(k.h, seen.h)
        }) {
            debug!("window {id} is at {seen:?}, not {known:?}");
            self.frames.insert(id, seen);
        }
    }

    pub(super) fn update_border(&mut self) {
        let wanted = self.wanted_border();
        if wanted != self.shown_border {
            self.shown_border = wanted;
            self.backend.show_border(wanted);
        }
    }
}

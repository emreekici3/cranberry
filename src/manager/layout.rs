//! Areas, targets and slots: where tiled windows should be.

use super::*;

impl<B: Backend> Manager<B> {
    pub(super) fn inner_area(&self) -> Rect {
        self.area.inset(&self.config.padding)
    }

    /// The inner area of the display a window at `frame` is on, by its
    /// centre. A floating window may be on any display, whichever is current.
    pub(super) fn inner_area_around(&self, frame: Rect) -> Rect {
        let (x, y) = (
            (frame.x + frame.w / 2) as f32,
            (frame.y + frame.h / 2) as f32,
        );
        self.displays
            .iter()
            .find(|d| d.frame.contains_point(x, y))
            .map_or(self.area, |d| d.area)
            .inset(&self.config.padding)
    }

    /// `cberry resize` for a floating window, by axis: the top-left corner
    /// stays, `right` and `down` grow it, `left` and `up` shrink it, by
    /// `amount` of the display. It grows no further than the display's edge
    /// and shrinks no smaller than a gesture leaves it.
    pub(super) fn resize_floating(
        &mut self,
        win: WinId,
        dir: Direction,
        amount: f32,
    ) -> Result<(), String> {
        let now = self
            .heading_of(win)
            .ok_or("the focused window is not managed")?;
        if !self.manageable.contains(&win) {
            return Err("the focused window cannot be resized".into());
        }
        let area = self.inner_area_around(now);
        let step = |len: i32| (len as f32 * amount).round() as i32;
        // A length grown or shrunk by `delta`, never past `room` nor below
        // the smallest size, unless it already was.
        let len = |now: i32, room: i32, delta: i32| {
            (now + delta)
                .min(room.max(now))
                .max(MIN_GESTURE_SIZE.min(now))
        };
        let mut frame = now;
        match dir {
            Direction::Right => frame.w = len(now.w, area.max_x() - now.x, step(area.w)),
            Direction::Left => frame.w = len(now.w, area.max_x() - now.x, -step(area.w)),
            Direction::Down => frame.h = len(now.h, area.max_y() - now.y, step(area.h)),
            Direction::Up => frame.h = len(now.h, area.max_y() - now.y, -step(area.h)),
        }
        if frame == now {
            return Err("the border is as far as it goes".into());
        }
        self.float_zooms.remove(&win);
        self.glide(win, frame);
        Ok(())
    }

    /// Where a window is, or will be once its animation ends: a key held
    /// down moves on from there, not from a frame in flight.
    pub(super) fn heading_of(&self, win: WinId) -> Option<Rect> {
        self.mover
            .heading(win)
            .or_else(|| self.frames.get(&win).copied())
    }

    /// Sends a floating window to `frame`, animated as tiled windows are.
    pub(super) fn glide(&mut self, win: WinId, frame: Rect) {
        let Some(&now) = self.frames.get(&win) else {
            return;
        };
        if let Some(frame) = self.mover.send(win, now, frame) {
            self.backend.update_frame(win, frame, now);
            self.frames.insert(win, frame);
        }
    }

    /// Where every tiled window belongs: its slot in the tree, or the zoomed
    /// window's larger area.
    pub(super) fn targets(&self) -> Vec<(WinId, Rect)> {
        let mut targets = self.slots();
        if let Some(zoomed) = self.zoom_rect() {
            for t in &mut targets {
                if t.0 == zoomed.0 {
                    t.1 = zoomed.1;
                }
            }
        }
        targets
    }

    /// The zoomed window and the area it covers.
    pub(super) fn zoom_rect(&self) -> Option<(WinId, Rect)> {
        zoom_rect(&self.tree, self.zoomed, self.inner_area(), self.config.gap)
    }

    /// `targets`, for the windows on every display.
    /// Sends each still tiled window on screen its frame again if it is not
    /// there, whatever cberry last noted of it.
    pub(super) fn refit(&mut self) {
        for (id, target) in self.all_targets() {
            if self.mover.in_motion(id) {
                continue;
            }
            if self.backend.window_frame(id) != Some(target) {
                self.backend.set_frame(id, target);
                self.frames.insert(id, target);
            }
        }
    }

    pub(super) fn all_targets(&self) -> Vec<(WinId, Rect)> {
        let mut out = self.targets();
        let gap = self.config.gap;
        for d in &self.displays {
            if d.space == self.active_space {
                continue;
            }
            let Some(state) = self.spaces.get(&d.space) else {
                continue;
            };
            let inner = d.area.inset(&self.config.padding);
            let zoomed = zoom_rect(&state.tree, state.zoomed, inner, gap);
            out.extend(
                state
                    .tree
                    .layout(inner, gap)
                    .into_iter()
                    .map(|(id, r)| match zoomed {
                        Some((z, rect)) if z == id => (id, rect),
                        _ => (id, r),
                    }),
            );
        }
        out
    }

    /// `slots`, for the windows on every display: the neighbours of a window
    /// at the edge of its display are on the next one.
    pub(super) fn all_slots(&self) -> Vec<(WinId, Rect)> {
        let mut out = self.slots();
        let gap = self.config.gap;
        for d in &self.displays {
            if d.space == self.active_space {
                continue;
            }
            if let Some(state) = self.spaces.get(&d.space) {
                out.extend(state.tree.layout(d.area.inset(&self.config.padding), gap));
            }
        }
        out
    }

    /// Frames as the tree lays them out, ignoring zoom: what the neighbours
    /// of a window are, for `focus` and `swap`.
    pub(super) fn slots(&self) -> Vec<(WinId, Rect)> {
        self.tree.layout(self.inner_area(), self.config.gap)
    }

    /// Sends every tiled window toward its slot in the tree.
    /// Puts every tiled window in its slot at once, without animating:
    /// while the user drags a border, the windows must keep up with it.
    pub(super) fn relayout_now(&mut self) {
        for (id, target) in self.targets() {
            self.mover.halt(id);
            let prev = self.frames.get(&id).copied().unwrap_or(target);
            if prev != target {
                self.backend.update_frame(id, target, prev);
                self.frames.insert(id, target);
            }
        }
    }

    pub(super) fn relayout(&mut self) {
        // A zoomed window that left the layout (closed, floated, moved to
        // another Space) takes its zoom with it.
        if self.zoomed.is_some_and(|(w, _)| !self.tree.contains(w)) {
            self.zoomed = None;
        }
        // A window the user is moving stays under the pointer.
        let held = match self.drag {
            Drag::Gesture(g) if g.action == MouseAction::Move => Some(g.win),
            _ => None,
        };
        for (id, target) in self.all_targets() {
            if Some(id) == held {
                continue;
            }
            let current = self.frames.get(&id).copied().unwrap_or(target);
            if let Some(frame) = self.mover.send(id, current, target) {
                self.backend.update_frame(id, frame, current);
                self.frames.insert(id, frame);
            }
        }
    }
}

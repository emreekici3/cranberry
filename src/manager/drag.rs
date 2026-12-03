//! Mouse gestures: grabbing, dragging and dropping windows.

use super::*;

impl<B: Backend> Manager<B> {
    pub(super) fn press(&mut self) {
        // Where everything was before the user touched it.
        self.before_drag.clone_from(&self.frames);
        let cursor = self.backend.cursor();
        // A click on another display makes it the current one.
        if let Some(space) = cursor.and_then(|c| self.other_display_at(c))
            && self.shown_spaces().contains(&space)
        {
            self.make_current(space);
        }
        let grabbed = cursor.and_then(|(x, y)| {
            let hit = |id: &WinId| self.frames.get(id).is_some_and(|f| f.contains_point(x, y));
            // A zoomed window is in front of the ones it covers.
            let zoomed = self.zoomed.map(|(w, _)| w).filter(hit);
            zoomed.or_else(|| {
                self.tree
                    .windows()
                    .into_iter()
                    .filter(|id| !self.mover.in_motion(*id))
                    .find(hit)
            })
        });
        if let Some(win) = grabbed {
            // A click focuses the window; know it now rather than when the
            // system gets round to saying so.
            self.focused = Some(win);
        }
        self.drag = grabbed.map_or(Drag::Other, Drag::Pressed);
    }

    pub(super) fn dragging(&mut self) {
        let off = |a: i32, b: i32| (a - b).abs() > DRAG_THRESHOLD;
        match self.drag {
            Drag::Pressed(win) => {
                if !self.config.drag_swap {
                    return;
                }
                let (Some(now), Some(&before)) =
                    (self.backend.window_frame(win), self.before_drag.get(&win))
                else {
                    return;
                };
                if off(now.w, before.w) || off(now.h, before.h) {
                    self.drag = Drag::Other; // a resize
                } else if off(now.x, before.x) || off(now.y, before.y) {
                    debug!("window {win} is being moved");
                    self.drag = Drag::Moving {
                        win,
                        target: None,
                        side: None,
                    };
                    self.dragging();
                }
            }
            Drag::Moving { win, target, side } => {
                let Some(cursor) = self.backend.cursor() else {
                    return;
                };
                let (target, side) = self.show_drop_target(win, (target, side), cursor, false);
                self.drag = Drag::Moving { win, target, side };
            }
            Drag::None | Drag::Other | Drag::Gesture(_) => {}
        }
    }

    /// Whether the grabbed window can still be moved: a tiled one must still
    /// be in this Space's layout, any window must still be on screen.
    pub(super) fn grab_is_valid(&self, grab: &Grab) -> bool {
        self.stack.contains(&grab.win) && (!grab.tiled || self.tree.contains(grab.win))
    }

    /// The button went down with the modifier held: grab the window under
    /// the pointer, wherever it was clicked.
    pub(super) fn gesture_started(&mut self, button: MouseButton) {
        let Some((x, y)) = self.backend.cursor() else {
            return;
        };
        let Some((win, frame)) = self.stack.iter().find_map(|id| {
            let f = *self.frames.get(id)?;
            f.contains_point(x, y).then_some((*id, f))
        }) else {
            debug!("mouse gesture at {x:.0},{y:.0}: no window there");
            return;
        };
        let action = self.config.mouse_action(button);
        let tiled = self.bring_display_of(win);
        if tiled && self.zoomed.is_some_and(|(w, _)| w == win) && action == MouseAction::Resize {
            // Resizing works on the split borders, which a zoom hides.
            self.zoomed = None;
            self.relayout();
        }
        self.mover.halt(win);
        self.backend.focus(win);
        if tiled {
            self.focused = Some(win);
        }
        let (cx, cy) = frame.center();
        let horizontal = if x < cx {
            Direction::Left
        } else {
            Direction::Right
        };
        let vertical = if y < cy {
            Direction::Up
        } else {
            Direction::Down
        };
        debug!("window {win} grabbed to {}", action.name());
        self.drag = Drag::Gesture(Grab {
            win,
            button,
            action,
            start: (x, y),
            frame,
            tiled,
            horizontal,
            vertical,
            target: None,
            side: None,
            moved: false,
        });
    }

    pub(super) fn gesture_moved(&mut self, mut grab: Grab) {
        let Some((x, y)) = self.backend.cursor() else {
            return;
        };
        let dx = (x - grab.start.0).round() as i32;
        let dy = (y - grab.start.1).round() as i32;
        if !grab.moved && dx.abs() <= DRAG_THRESHOLD && dy.abs() <= DRAG_THRESHOLD {
            // A click: nothing moves, nothing swaps.
            return;
        }
        grab.moved = true;
        let f = grab.frame;
        match grab.action {
            MouseAction::Move => {
                let frame = Rect::new(f.x + dx, f.y + dy, f.w, f.h);
                let prev = self.frames.get(&grab.win).copied().unwrap_or(f);
                if frame != prev {
                    self.backend.update_frame(grab.win, frame, prev);
                    self.frames.insert(grab.win, frame);
                    self.float_zooms.remove(&grab.win);
                }
                let insert = self
                    .config
                    .mouse_insert_modifier
                    .is_some_and(|k| self.backend.modifier_held(k));
                if grab.tiled && (self.config.drag_swap || insert) {
                    (grab.target, grab.side) =
                        self.show_drop_target(grab.win, (grab.target, grab.side), (x, y), insert);
                }
            }
            MouseAction::Resize => {
                let (mut left, mut top, mut right, mut bottom) = (f.x, f.y, f.max_x(), f.max_y());
                match grab.horizontal {
                    Direction::Left => left = (left + dx).min(right - MIN_GESTURE_SIZE),
                    _ => right = (right + dx).max(left + MIN_GESTURE_SIZE),
                }
                match grab.vertical {
                    Direction::Up => top = (top + dy).min(bottom - MIN_GESTURE_SIZE),
                    _ => bottom = (bottom + dy).max(top + MIN_GESTURE_SIZE),
                }
                let frame = Rect::new(left, top, right - left, bottom - top);
                if grab.tiled {
                    // The dragged edges become split borders; the layout
                    // follows, neighbours included.
                    let (area, gap) = (self.inner_area(), self.config.gap);
                    // A neighbour that would not shrink takes the border
                    // back, and stops it there.
                    if self.learn_refusals() {
                        self.relayout_now();
                        self.drag = Drag::Gesture(grab);
                        return;
                    }
                    let before = self.tree.clone();
                    let coord = |dir| match dir {
                        Direction::Left => frame.x - gap,
                        Direction::Up => frame.y - gap,
                        Direction::Right => frame.max_x(),
                        Direction::Down => frame.max_y(),
                    };
                    if dx != 0 {
                        self.tree.set_border(
                            grab.win,
                            grab.horizontal,
                            coord(grab.horizontal),
                            area,
                            gap,
                        );
                    }
                    if dy != 0 {
                        self.tree.set_border(
                            grab.win,
                            grab.vertical,
                            coord(grab.vertical),
                            area,
                            gap,
                        );
                    }
                    if self.squeezes_a_window() {
                        self.tree = before;
                    } else if self.tree != before {
                        self.remember_fit(before);
                    }
                    self.relayout_now();
                } else {
                    let prev = self.frames.get(&grab.win).copied().unwrap_or(f);
                    if frame != prev {
                        self.backend.update_frame(grab.win, frame, prev);
                        self.frames.insert(grab.win, frame);
                        self.float_zooms.remove(&grab.win);
                    }
                }
            }
        }
        self.drag = Drag::Gesture(grab);
    }

    pub(super) fn gesture_ended(&mut self, grab: Grab) {
        self.drag = Drag::None;
        let now = self.frames.get(&grab.win).copied().unwrap_or(grab.frame);
        let pointer = self.backend.cursor().unwrap_or(grab.start);
        debug!(
            "window {} let go: pointer moved {:.0},{:.0}, window now at {},{} {}x{}",
            grab.win,
            pointer.0 - grab.start.0,
            pointer.1 - grab.start.1,
            now.x,
            now.y,
            now.w,
            now.h
        );
        if grab.action == MouseAction::Move && grab.tiled {
            self.set_overlay(None);
            // Onto a window of another display: it goes there.
            let elsewhere = grab
                .target
                .and_then(|t| self.tiled_space_of(t).map(|s| (t, s)))
                .filter(|(_, s)| *s != self.active_space);
            if let Some((other, space)) = elsewhere {
                match grab.side {
                    Some(side) => {
                        self.move_to_display(grab.win, space, Some(other), Some(side));
                    }
                    None => {
                        self.exchange(grab.win, other);
                    }
                }
                self.relayout();
                return;
            }
            // Onto another display with no window under the pointer.
            if grab.target.is_none()
                && let Some(space) = self.other_display_at(pointer)
            {
                self.move_to_display(grab.win, space, None, None);
                self.relayout();
                return;
            }
            let target = grab.target.filter(|t| self.tree.contains(*t));
            if let Some(other) = target.filter(|_| self.tree.contains(grab.win)) {
                let mut tree = self.tree.clone();
                match grab.side {
                    Some(side) => {
                        tree.remove(grab.win);
                        tree.insert_at(grab.win, other, side);
                    }
                    None => {
                        tree.swap(grab.win, other);
                    }
                }
                {
                    match grab.side {
                        Some(side) => info!("putting window {} {side:?} of {other}", grab.win),
                        None => info!("swapping window {} with {other}", grab.win),
                    }
                    if self
                        .zoomed
                        .is_some_and(|(w, _)| w == grab.win || w == other)
                    {
                        self.zoomed = None;
                    }
                    self.tree = tree;
                }
            }
            // Back into a slot, animated from where it was let go.
            self.relayout();
        }
    }

    /// Highlights the tiled window under the pointer that `win` would swap
    /// with if dropped now, and returns it. With `insert`, only the half of
    /// it `win` would take is highlighted, and that side is returned too.
    ///
    /// The highlight covers the window where it really is, which is not
    /// always its slot: some apps round their size to a text grid, others
    /// will not shrink to it. The pointer is matched against the same frames,
    /// so what is highlighted is what a drop hits.
    pub(super) fn show_drop_target(
        &mut self,
        win: WinId,
        _current: (Option<WinId>, Option<Direction>),
        (x, y): (f32, f32),
        insert: bool,
    ) -> (Option<WinId>, Option<Direction>) {
        let under = self
            .all_targets()
            .into_iter()
            .filter(|(id, _)| *id != win)
            .map(|(id, slot)| (id, slot, self.drawn_frame(id, slot)))
            .filter(|(_, _, frame)| frame.contains_point(x, y))
            // Where frames overlap, the window whose slot it is wins.
            .max_by_key(|(_, slot, _)| slot.contains_point(x, y));
        // A window carried to another display joins it, splitting the
        // window there rather than trading places with it.
        let insert = insert || under.is_some_and(|(id, _, _)| !self.tree.contains(id));
        let side = under
            .filter(|_| insert)
            .map(|(_, _, frame)| frame.nearest_side(x, y));
        self.set_overlay(under.map(|(id, _, frame)| Overlay {
            rect: side.map_or(frame, |s| frame.half(s)),
            above: id,
            color: self.config.drag_color,
        }));
        (under.map(|(id, _, _)| id), side)
    }

    /// Where a tiled window is on screen: its last known frame, or its slot
    /// while it is still sliding there.
    pub(super) fn drawn_frame(&self, id: WinId, slot: Rect) -> Rect {
        if self.mover.in_motion(id) {
            return slot;
        }
        self.frames.get(&id).copied().unwrap_or(slot)
    }

    /// Shows or hides the drop highlight, touching the screen only when it
    /// changes.
    pub(super) fn set_overlay(&mut self, overlay: Option<Overlay>) {
        if overlay != self.shown_overlay {
            self.shown_overlay = overlay;
            self.backend.show_overlay(overlay);
        }
    }

    pub(super) fn release(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Moving { win, target, side } => {
                self.set_overlay(None);
                // Animate from where the user let go.
                if let Some(now) = self.backend.window_frame(win) {
                    self.frames.insert(win, now);
                }
                let cursor = self.backend.cursor();
                match target {
                    Some(other) if !self.tree.contains(other) => {
                        if let Some(space) = self.tiled_space_of(other) {
                            self.move_to_display(win, space, Some(other), side);
                        }
                    }
                    None if let Some(space) = cursor.and_then(|c| self.other_display_at(c)) => {
                        self.move_to_display(win, space, None, None);
                    }
                    Some(other) => {
                        let mut tree = self.tree.clone();
                        tree.swap(win, other);
                        info!("swapping window {win} with {other}");
                        self.tree = tree;
                    }
                    None => debug!("window {win} dropped on no window; returning it"),
                }
                self.relayout();
            }
            _ => {
                // A resize ends here: read where windows ended up, then
                // turn the dragged edges into split borders. A window bigger
                // than its slot now is the user's doing, not its app's.
                self.by_hand = true;
                self.sync();
                self.by_hand = false;
                if self.reconcile_drag() {
                    self.relayout();
                }
            }
        }
    }

    /// Works out what the user did with the mouse, by comparing every tiled
    /// window with its frame from before the button went down. Only the
    /// window that changed the most counts: one window is dragged at a time.
    /// Returns whether the layout needs to be re-applied.
    pub(super) fn reconcile_drag(&mut self) -> bool {
        use crate::geometry::Direction::{Down, Left, Right, Up};

        let off = |a: i32, b: i32| (a - b).abs() > DRAG_THRESHOLD;
        let dragged = self
            .tree
            .windows()
            .into_iter()
            .filter(|id| !self.mover.in_motion(*id))
            .filter_map(|id| {
                let before = *self.before_drag.get(&id)?;
                let after = *self.frames.get(&id)?;
                let change = (after.x - before.x).abs()
                    + (after.y - before.y).abs()
                    + (after.max_x() - before.max_x()).abs()
                    + (after.max_y() - before.max_y()).abs();
                (change > DRAG_THRESHOLD).then_some((change, id, before, after))
            })
            .max_by_key(|(change, ..)| *change);
        let Some((_, id, before, after)) = dragged else {
            return false;
        };

        if self.zoomed.is_some_and(|(w, _)| w == id) {
            // Its frame is not its slot, so its edges say nothing about the
            // borders; the user is done with the zoom.
            debug!("zoomed window {id} changed by mouse; unzooming it");
            self.zoomed = None;
            return true;
        }
        if !off(after.w, before.w) && !off(after.h, before.h) {
            debug!("window {id} moved by mouse; returning it to its slot");
            return true;
        }
        // Each edge the user dragged becomes a border position in the tree,
        // as far as the windows there accept.
        let (area, gap) = (self.inner_area(), self.config.gap);
        let unchanged = self.tree.clone();
        if off(after.max_x(), before.max_x()) {
            self.tree.set_border(id, Right, after.max_x(), area, gap);
        }
        if off(after.x, before.x) {
            self.tree.set_border(id, Left, after.x - gap, area, gap);
        }
        if off(after.max_y(), before.max_y()) {
            self.tree.set_border(id, Down, after.max_y(), area, gap);
        }
        if off(after.y, before.y) {
            self.tree.set_border(id, Up, after.y - gap, area, gap);
        }
        if self.squeezes_a_window() {
            self.tree = unchanged;
        } else {
            self.remember_fit(unchanged);
        }
        debug!("window {id} resized by mouse");
        true
    }
}

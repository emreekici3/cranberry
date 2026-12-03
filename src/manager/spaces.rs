//! Spaces and displays: switching, moving windows between them, focus bookkeeping.

use super::*;

impl<B: Backend> Manager<B> {
    /// A Space just came on screen: its last window gets the keyboard back,
    /// if the focus was left behind on a Space no longer shown.
    pub(super) fn land_on_space(&mut self, focused_now: Option<WinId>) {
        let left_behind = focused_now.is_none_or(|f| {
            self.tiled_space_of(f)
                .is_some_and(|s| s != self.active_space)
        });
        if let Some(win) = self.focused.filter(|_| left_behind) {
            self.backend.focus(win);
        }
    }

    /// Puts the current layout away and brings out the one of `space`.
    pub(super) fn switch_space(&mut self, space: u64) {
        debug!("Space {} -> {space}", self.active_space);
        self.previous_space = Some(self.active_space);
        for id in self.tree.windows() {
            self.mover.halt(id);
        }
        if std::mem::replace(&mut self.drag, Drag::None) != Drag::None {
            self.set_overlay(None);
        }
        let old = SpaceState {
            tree: std::mem::take(&mut self.tree),
            focused: self.focused.take(),
            zoomed: self.zoomed.take(),
        };
        if !old.tree.is_empty() {
            self.spaces.insert(self.active_space, old);
        }
        if let Some(state) = self.spaces.remove(&space) {
            self.tree = state.tree;
            self.focused = state.focused;
            self.zoomed = state.zoomed;
        }
        self.active_space = space;
    }

    /// Makes the display showing `space` the current one, the one commands
    /// act on. Both stay on screen, so nothing stops moving.
    pub(super) fn make_current(&mut self, space: u64) {
        if space == self.active_space {
            return;
        }
        debug!("display of Space {space} is now the current one");
        let old = SpaceState {
            tree: std::mem::take(&mut self.tree),
            focused: self.focused.take(),
            zoomed: self.zoomed.take(),
        };
        if !old.tree.is_empty() {
            self.spaces.insert(self.active_space, old);
        }
        if let Some(state) = self.spaces.remove(&space) {
            self.tree = state.tree;
            self.focused = state.focused;
            self.zoomed = state.zoomed;
        }
        self.active_space = space;
        self.area = self.display_area(space);
    }

    /// The Space of the current display: the one with the focused window
    /// (before cberry has first looked, the main display's).
    pub(super) fn current_space(&mut self) -> u64 {
        if self.displays.is_empty() {
            self.backend.active_space()
        } else {
            self.active_space
        }
    }

    /// The Spaces the displays show, the main display's first. Never empty
    /// once cberry has looked: before that, the current Space.
    pub(super) fn shown_spaces(&self) -> Vec<u64> {
        if self.displays.is_empty() {
            return vec![self.active_space];
        }
        self.displays.iter().map(|d| d.space).collect()
    }

    pub(super) fn display_of_space(&self, space: u64) -> Option<&Display> {
        self.displays.iter().find(|d| d.space == space)
    }

    /// The tiling area of the display showing `space`; the current one's
    /// for a Space not on screen (where it will be shown is not known).
    pub(super) fn display_area(&self, space: u64) -> Rect {
        self.display_of_space(space)
            .or_else(|| self.display_of_space(self.active_space))
            .map_or(self.area, |d| d.area)
    }

    pub(super) fn inner_area_of(&self, space: u64) -> Rect {
        self.display_area(space).inset(&self.config.padding)
    }

    /// The Space whose layout window `id` is in.
    pub(super) fn tiled_space_of(&self, id: WinId) -> Option<u64> {
        if self.tree.contains(id) {
            return Some(self.active_space);
        }
        self.spaces
            .iter()
            .find(|(_, s)| s.tree.contains(id))
            .map(|(&space, _)| space)
    }

    /// The layout of `space`, if it has one.
    pub(super) fn tree_of_mut(&mut self, space: u64) -> Option<&mut BspTree> {
        if space == self.active_space {
            Some(&mut self.tree)
        } else {
            self.spaces.get_mut(&space).map(|s| &mut s.tree)
        }
    }

    /// Swaps two tiled windows, on one display or across two. The display
    /// of `a` stays current, as `b`'s place now has `a`.
    pub(super) fn exchange(&mut self, a: WinId, b: WinId) -> bool {
        let (Some(sa), Some(sb)) = (self.tiled_space_of(a), self.tiled_space_of(b)) else {
            return false;
        };
        if self.zoomed.is_some_and(|(w, _)| w == a || w == b) {
            self.zoomed = None;
        }
        if sa == sb {
            return self.tree_of_mut(sa).is_some_and(|t| t.swap(a, b));
        }
        for (space, old, new) in [(sa, a, b), (sb, b, a)] {
            if let Some(tree) = self.tree_of_mut(space) {
                tree.replace(old, new);
            }
            if let Some(state) = self.spaces.get_mut(&space) {
                if state.focused == Some(old) {
                    state.focused = Some(new);
                }
                if state.zoomed.is_some_and(|(w, _)| w == old) {
                    state.zoomed = None;
                }
            }
        }
        self.make_current(sb);
        self.focused = Some(a);
        info!("window {a} swapped with window {b} across displays");
        true
    }

    /// Moves tiled window `win` into the layout of the display showing
    /// `space`, next to `next_to` (on `side` of it, if given) or else to the
    /// window last focused there. That display becomes the current one.
    pub(super) fn move_to_display(
        &mut self,
        win: WinId,
        space: u64,
        next_to: Option<WinId>,
        side: Option<Direction>,
    ) -> bool {
        let Some(from) = self.tiled_space_of(win) else {
            return false;
        };
        if from == space {
            return false;
        }
        if self.zoomed.is_some_and(|(w, _)| w == win) {
            self.zoomed = None;
        }
        self.remove_from_space(from, win);
        if self.focused == Some(win) {
            self.focused = self.tree.windows().last().copied();
        }
        self.make_current(space);
        let (inner, gap, ratio) = (self.inner_area(), self.config.gap, self.config.split_ratio);
        let target = next_to
            .filter(|t| self.tree.contains(*t))
            .or(self.focused.filter(|t| self.tree.contains(*t)))
            .or_else(|| self.tree.windows().last().copied());
        match (target, side) {
            (Some(t), Some(side)) => {
                self.tree.insert_at(win, t, side);
            }
            _ => {
                self.tree.insert(win, target, inner, gap, ratio);
            }
        }
        self.focused = Some(win);
        info!("window {win} moved to another display");
        true
    }

    /// The Space of the display next to the current one in direction `dir`.
    pub(super) fn display_toward(&self, dir: Direction) -> Option<u64> {
        let frames: Vec<(WinId, Rect)> = self
            .displays
            .iter()
            .enumerate()
            .map(|(i, d)| (i as WinId, d.frame))
            .collect();
        let here = self
            .displays
            .iter()
            .position(|d| d.space == self.active_space)?;
        let next = bsp::neighbor(&frames, here as WinId, dir)?;
        self.displays.get(next as usize).map(|d| d.space)
    }

    /// The Space shown on the display `target` names: the next or previous
    /// one, or one by number, counting from 1 left to right (top to bottom
    /// where two are one above the other).
    pub(super) fn resolve_display(&self, target: DisplayTarget) -> Result<u64, String> {
        let mut order: Vec<&Display> = self.displays.iter().collect();
        order.sort_by_key(|d| (d.frame.x, d.frame.y));
        let count = order.len();
        let here = order
            .iter()
            .position(|d| d.space == self.active_space)
            .unwrap_or(0);
        let i = match target {
            DisplayTarget::Next => (here + 1) % count,
            DisplayTarget::Prev => (here + count - 1) % count,
            DisplayTarget::Number(n) if n <= count => n - 1,
            DisplayTarget::Number(n) => return Err(format!("there is no display {n}")),
        };
        Ok(order[i].space)
    }

    /// The Space of the display at a point, if it is on another display
    /// than the current one.
    pub(super) fn other_display_at(&self, (x, y): (f32, f32)) -> Option<u64> {
        self.displays
            .iter()
            .find(|d| d.frame.contains_point(x, y))
            .map(|d| d.space)
            .filter(|s| *s != self.active_space)
    }

    /// Makes current the display of window `id`, if it is tiled on another
    /// display on screen. Returns whether it is now in the current layout.
    pub(super) fn bring_display_of(&mut self, id: WinId) -> bool {
        if let Some(space) = self.tiled_space_of(id)
            && space != self.active_space
            && self.shown_spaces().contains(&space)
        {
            self.make_current(space);
        }
        self.tree.contains(id)
    }

    /// The window a new window `id` splits: the focused one. But opening a
    /// window in an app that already has one (`open -na Terminal` from a
    /// shortcut, say) first brings that app to the front, and focus jumps
    /// to its old window just before the new one shows up. The window the
    /// user was in before that jump is the one meant.
    pub(super) fn split_target(&self, id: WinId) -> Option<WinId> {
        const JUMP_SECS: f64 = 0.6;
        let app = self.apps.get(&id);
        let jumped = self.focus_moved.filter(|&(prev, at)| {
            self.clock - at < JUMP_SECS
                && self.tree.contains(prev)
                && app.is_some()
                && self.focused.and_then(|f| self.apps.get(&f)) == app
                && self.apps.get(&prev) != app
        });
        match jumped {
            Some((prev, _)) => Some(prev),
            None => self.focused,
        }
    }

    /// Asks the system which window has focus and follows it, but only
    /// when the answer changed: the system's answer can lag or get stuck
    /// (the Accessibility API is slow to notice a click), and a stale one
    /// must not undo a focus change cberry saw first. Returns the answer.
    pub(super) fn sync_focus(&mut self) -> Option<WinId> {
        let now = self.backend.focused_window();
        self.note_focus(now);
        now
    }

    /// `sync_focus` with the system's answer `now` already asked for. Focus
    /// on a window of another display makes that display the current one.
    pub(super) fn note_focus(&mut self, now: Option<WinId>) {
        if now != self.reported_focus {
            self.reported_focus = now;
            if let Some(f) = now.filter(|f| self.bring_display_of(*f)) {
                if let Some(prev) = self.focused.filter(|p| *p != f) {
                    self.focus_moved = Some((prev, self.clock));
                }
                self.focused = Some(f);
            }
        }
    }

    /// Every tiled window, with the Space whose layout it is in.
    pub(super) fn all_tiled(&self) -> Vec<(u64, WinId)> {
        let mut out: Vec<(u64, WinId)> = self
            .tree
            .windows()
            .into_iter()
            .map(|id| (self.active_space, id))
            .collect();
        for (&space, state) in &self.spaces {
            out.extend(state.tree.windows().into_iter().map(|id| (space, id)));
        }
        out
    }

    pub(super) fn is_tiled_anywhere(&self, id: WinId) -> bool {
        self.tree.contains(id) || self.spaces.values().any(|s| s.tree.contains(id))
    }

    /// Notes where `id` sits in the layout of `space`, to tile it there again.
    pub(super) fn remember_spot(&mut self, space: u64, id: WinId) {
        let tree = if space == self.active_space {
            Some(&self.tree)
        } else {
            self.spaces.get(&space).map(|state| &state.tree)
        };
        if let Some(spot) = tree.and_then(|t| t.spot(id)) {
            self.spots.insert(id, (space, spot));
        }
    }

    /// Has the places remembered in the layout on screen follow a change
    /// made to it, so windows still go back where it would have put them.
    pub(super) fn reshape_spots(&mut self, change: Reshape) {
        for (space, spot) in self.spots.values_mut() {
            if *space == self.active_space {
                spot.reshape(&change);
            }
        }
    }

    pub(super) fn remove_from_space(&mut self, space: u64, id: WinId) {
        self.mover.halt(id);
        if space == self.active_space {
            self.tree.remove(id);
        } else if let Some(state) = self.spaces.get_mut(&space) {
            state.tree.remove(id);
            if state.focused == Some(id) {
                state.focused = state.tree.windows().last().copied();
            }
            if state.tree.is_empty() {
                self.spaces.remove(&space);
            }
        }
    }
}

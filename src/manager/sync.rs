//! Keeping the layout in step with the windows macOS reports.

use super::*;

impl<B: Backend> Manager<B> {
    pub(super) fn sync(&mut self) {
        // Before the layout changes below: the slots now are the ones the
        // windows were last sent to.
        let mut dirty = self.learn_refusals();

        let mut displays = self.backend.displays();
        let dock_stuck = self.backend.dock_stuck();
        let dock_cleared = self.dock_stuck && !dock_stuck;
        self.dock_stuck = dock_stuck;
        if displays.is_empty() {
            let area = self.backend.tiling_area();
            let space = self.backend.active_space();
            displays.push(Display {
                frame: area,
                area,
                space,
            });
        }
        if displays != self.displays {
            debug!("displays: {displays:?}");
            // Spaces no longer on screen: their windows stop moving.
            for d in &self.displays {
                if !displays.iter().any(|n| n.space == d.space)
                    && let Some(state) = self.spaces.get(&d.space)
                {
                    for id in state.tree.windows() {
                        self.mover.halt(id);
                    }
                }
            }
            self.displays = displays;
            dirty = true;
        }
        let shown = self.shown_spaces();

        // The current display: the one with the focused window, else the
        // one that was current while it is still there, else the main one.
        let focused_now = self.backend.focused_window();
        let space = focused_now
            .and_then(|f| self.tiled_space_of(f))
            .filter(|s| shown.contains(s))
            .or_else(|| {
                shown
                    .contains(&self.active_space)
                    .then_some(self.active_space)
            })
            .unwrap_or(shown[0]);
        if space != self.active_space {
            if shown.contains(&self.active_space) {
                self.make_current(space);
            } else {
                self.switch_space(space);
                self.land_on_space(focused_now);
            }
            dirty = true;
        }
        let area = self.display_area(space);
        if area != self.area {
            self.area = area;
            dirty = true;
        }

        self.note_focus(focused_now);

        let windows = self.backend.windows();
        let on_screen: HashSet<WinId> = windows.iter().map(|w| w.id).collect();
        let alive = self
            .backend
            .alive_windows()
            .unwrap_or_else(|| on_screen.clone());

        // Ask where every window we know of really is, rather than trusting
        // what is on screen: right after a Space switch the screen still
        // shows the old Space's windows for a moment.
        let mut ids: Vec<WinId> = self.all_tiled().into_iter().map(|(_, id)| id).collect();
        let extra: Vec<WinId> = on_screen
            .iter()
            .copied()
            .filter(|id| !ids.contains(id))
            .collect();
        ids.extend(extra);
        let spaces = self.backend.window_spaces(&ids);
        // Right after a Space switch the screen still shows windows cberry
        // tiles on another Space. Only those count: a window on every Space
        // is always on screen and says nothing.
        let switching = self.all_tiled().iter().any(|(_, id)| {
            on_screen.contains(id) && spaces.get(id).is_some_and(|s| !shown.contains(s))
        }) || (!self.tree.is_empty()
            && !self.tree.windows().iter().any(|w| on_screen.contains(w)));
        let frames_now: HashMap<WinId, Rect> = windows.iter().map(|w| (w.id, w.frame)).collect();
        let hands_off = self.drag == Drag::None && !self.mouse_was_down;

        // Floating Spaces have no layout; their windows stay where they are.
        let float_spaces = self.float_space_ids();
        if float_spaces.contains(&space) && !self.tree.is_empty() {
            debug!("Space {space} floats: leaving its windows be");
            for id in self.tree.windows() {
                self.mover.halt(id);
            }
            self.tree = BspTree::new();
            self.zoomed = None;
            self.focused = None;
        }
        self.spaces.retain(|s, _| !float_spaces.contains(s));

        let mut moved = Vec::new();
        for (tree_space, id) in self.all_tiled() {
            let leave = if !alive.contains(&id) {
                Some("closed")
            } else {
                let on_display = shown.contains(&tree_space);
                match spaces.get(&id) {
                    None => Some("minimised or hidden"),
                    // Between two displays on screen, the layout decides
                    // where a window goes (macOS says it is on the other
                    // display's Space while it slides there); only one the
                    // user put there and left there has moved.
                    Some(&s)
                        if s != tree_space
                            && on_display
                            && shown.contains(&s)
                            && !(hands_off
                                && !self.mover.in_motion(id)
                                && frames_now.get(&id).is_some_and(|f| {
                                    self.display_of_space(s).is_some_and(|d| {
                                        let (x, y) = f.center();
                                        d.frame.contains_point(x, y)
                                    })
                                })) =>
                    {
                        None
                    }
                    Some(&s) if s != tree_space => {
                        moved.push((s, id));
                        Some("moved to another Space")
                    }
                    Some(_) if on_display && !on_screen.contains(&id) && !switching => {
                        Some("minimised or hidden")
                    }
                    Some(_) if on_display && !on_screen.contains(&id) => {
                        debug!("window {id} is off screen; kept while a Space switch settles");
                        None
                    }
                    Some(_) => None,
                }
            };
            if let Some(reason) = leave {
                debug!("window {id} leaves the layout of Space {tree_space}: {reason}");
                if reason == "moved to another Space" {
                    self.remember_spot(tree_space, id);
                }
                self.remove_from_space(tree_space, id);
                dirty |= shown.contains(&tree_space);
            }
        }
        // A window moved to another Space joins that Space's layout. One
        // moved to a Space on screen is picked up below.
        for (s, id) in moved {
            if !shown.contains(&s) && !float_spaces.contains(&s) {
                let (inner, gap, ratio) =
                    (self.inner_area(), self.config.gap, self.config.split_ratio);
                let spot = self.spots.remove(&id).map(|(_, spot)| spot);
                let state = self.spaces.entry(s).or_default();
                match spot {
                    Some(spot) => state.tree.insert_at_spot(id, &spot),
                    None => state.tree.insert(id, state.focused, inner, gap, ratio),
                };
            }
        }

        self.floating.retain(|w| alive.contains(w));
        self.float_zooms.retain(|w, _| alive.contains(w));
        // A place is kept only until the window is back in a layout.
        let placed: Vec<WinId> = self
            .spots
            .keys()
            .copied()
            .filter(|w| !alive.contains(w) || self.is_tiled_anywhere(*w))
            .collect();
        for w in placed {
            self.spots.remove(&w);
        }
        if !self.synced {
            self.synced = true;
            self.seen.extend(alive.iter().copied());
        }
        self.seen.retain(|w| alive.contains(w));
        self.closed.retain(|w| on_screen.contains(w));
        self.frames.retain(|w, _| on_screen.contains(w));
        self.apps.retain(|w, _| alive.contains(w));
        if self.focused.is_some_and(|f| !self.tree.contains(f)) {
            self.focused = None;
        }

        // Open windows in the order the backend lists them, but put the
        // focused one last so it ends up next to where the user is looking.
        self.stack = windows.iter().map(|w| w.id).collect();
        self.manageable = windows
            .iter()
            .filter(|w| w.tileable)
            .map(|w| w.id)
            .collect();
        self.movable = windows.iter().filter(|w| w.movable).map(|w| w.id).collect();
        self.close_scratchpads_left_behind(&shown);
        let mut new = Vec::new();
        for info in windows {
            if !self.mover.in_motion(info.id) {
                self.frames.insert(info.id, info.frame);
            }
            self.apps.insert(info.id, info.app.clone());
            // A window counts as seen once cberry can manage it: a new one is
            // often listed a poll or two before its Accessibility element
            // turns up, and the rule must still apply then.
            if info.movable && !self.seen.contains(&info.id) {
                // A grid rule floats the window at its cell (a fixed-size
                // one too); a Space rule then may still send it away (it
                // keeps its place there).
                let placed = self.show_started_scratchpad(&info) || self.place_by_grid(&info);
                if placed || info.tileable {
                    self.seen.insert(info.id);
                }
                if (info.tileable && self.send_by_rule(info.id, &info.app)) || placed {
                    continue;
                }
            }
            let on = spaces.get(&info.id).copied();
            let wanted = info.tileable
                && on.is_some_and(|s| shown.contains(&s) && !float_spaces.contains(&s))
                && !self.floating.contains(&info.id)
                && !self.closed.contains(&info.id)
                && !self.is_scratchpad_app(&info.app)
                && !self
                    .config
                    .float_apps
                    .iter()
                    .any(|a| app_matches(a, &info.app));
            if let Some(s) = on.filter(|_| wanted && !self.is_tiled_anywhere(info.id)) {
                new.push((info.id, s));
            }
        }
        dirty |= self.keep_layouts(&mut new, focused_now);
        new.sort_by_key(|(w, _)| Some(*w) == focused_now);
        for (id, s) in new {
            if s == self.active_space {
                let target = self.split_target(id);
                self.tile(id, target);
                if focused_now == Some(id) || self.focused.is_none() {
                    self.focused = Some(id);
                }
            } else {
                // On another display: next to the window last focused there.
                let (inner, gap, ratio) = (
                    self.inner_area_of(s),
                    self.config.gap,
                    self.config.split_ratio,
                );
                let state = self.spaces.entry(s).or_default();
                let target = state
                    .focused
                    .filter(|t| state.tree.contains(*t))
                    .or_else(|| state.tree.windows().last().copied());
                let spot = self.spots.remove(&id).map(|(_, spot)| spot);
                let state = self.spaces.entry(s).or_default();
                match spot {
                    Some(spot) => state.tree.insert_at_spot(id, &spot),
                    None => {
                        debug!("tiling window {id} next to {target:?} on another display");
                        state.tree.insert(id, target, inner, gap, ratio)
                    }
                };
                state.focused = Some(id);
                if focused_now == Some(id) {
                    self.make_current(s);
                    self.focused = Some(id);
                }
            }
            dirty = true;
        }

        if dirty {
            self.relayout();
        }
        // Apps kept their windows out of the Dock's room while macOS held
        // it; nothing else tells them it is free again.
        if dock_cleared {
            info!("macOS no longer keeps room for the hidden Dock: fitting windows again");
            self.refit();
        }
    }

    /// Notes windows bigger than their slot (an app's minimum size), and
    /// when the last resize squeezed one so, takes it back. Returns whether
    /// the layout changed.
    pub(super) fn learn_refusals(&mut self) -> bool {
        // A window the user is dragging by hand is not refusing anything.
        let by_hand = self.by_hand
            || ((self.backend.mouse_down() || self.mouse_was_down)
                && !matches!(self.drag, Drag::Gesture(_)));
        if by_hand {
            self.oversized.clear();
            return false;
        }
        let now = std::time::Instant::now();
        self.refused
            .retain(|_, (.., at)| now.duration_since(*at) < REFUSAL_MEMORY);
        let zoomed = self.zoomed.map(|(w, _)| w);
        let mut learned = false;
        let mut oversized = HashMap::new();
        for (id, slot) in self.slots() {
            // Only a window done moving says what it takes.
            if Some(id) == zoomed || self.mover.in_motion(id) {
                continue;
            }
            let Some(f) = self
                .backend
                .server_frame(id)
                .or_else(|| self.backend.window_frame(id))
            else {
                continue;
            };
            let wide = f.w > slot.w + REFUSAL_SLACK;
            let tall = f.h > slot.h + REFUSAL_SLACK;
            if !wide && !tall {
                continue;
            }
            // Known already: nothing to wait for, so no more looks for it.
            if let Some(entry) = self.refused.get_mut(&id)
                && (!wide || entry.0 >= f.w)
                && (!tall || entry.1 >= f.h)
            {
                entry.2 = now;
                continue;
            }
            let size = (f.w, f.h);
            let since = match self.oversized.get(&id) {
                Some(&(s, at)) if s == size => at,
                _ => now,
            };
            oversized.insert(id, (size, since));
            // A window changed since the last look may be one the user is
            // resizing by hand: the look after says.
            if now.duration_since(since) < REFUSAL_PROOF || self.frames.get(&id) != Some(&f) {
                continue;
            }
            let entry = self.refused.entry(id).or_insert((0, 0, now));
            if wide && f.w > entry.0 {
                entry.0 = f.w;
                learned = true;
            }
            if tall && f.h > entry.1 {
                entry.1 = f.h;
                learned = true;
            }
            entry.2 = now;
        }
        self.oversized = oversized;
        let mut back = false;
        if learned {
            while self.squeezes_a_window() {
                let Some(tree) = self.fit_back.pop() else {
                    break;
                };
                self.tree = tree;
                back = true;
            }
        }
        if back {
            debug!("a window will not get that small: the border goes back");
        }
        back
    }

    /// Keeps `tree`, the layout before a resize, to step back to.
    pub(super) fn remember_fit(&mut self, tree: BspTree) {
        const KEPT: usize = 240;
        if self.fit_back.len() >= KEPT {
            self.fit_back.remove(0);
        }
        self.fit_back.push(tree);
    }

    /// Whether the layout gives a window less room than it lately kept.
    pub(super) fn squeezes_a_window(&self) -> bool {
        self.slots().iter().any(|(id, slot)| {
            // All the room it keeps: less, and it reaches into the gap.
            self.refused
                .get(id)
                .is_some_and(|&(w, h, _)| slot.w < w || slot.h < h)
        })
    }

    /// Windows found on a Space with no layout yet, as when cberry starts,
    /// stay where they are if they are tiled already. Takes those out of
    /// `new`. Returns whether any were.
    pub(super) fn keep_layouts(
        &mut self,
        new: &mut Vec<(WinId, u64)>,
        focused: Option<WinId>,
    ) -> bool {
        let spaces: HashSet<u64> = new.iter().map(|(_, s)| *s).collect();
        let mut kept = false;
        for space in spaces {
            let empty = if space == self.active_space {
                self.tree.is_empty()
            } else {
                self.spaces.get(&space).is_none_or(|s| s.tree.is_empty())
            };
            let frames: Vec<(WinId, Rect)> = new
                .iter()
                .filter(|(_, s)| *s == space)
                .filter_map(|(id, _)| self.frames.get(id).map(|f| (*id, *f)))
                .collect();
            if !empty || frames.len() < 2 {
                continue;
            }
            let area = self.inner_area_of(space);
            let Some(tree) = BspTree::from_frames(&frames, area, self.config.gap) else {
                continue;
            };
            debug!("keeping the layout of Space {space}");
            let target = focused
                .filter(|f| tree.contains(*f))
                .or_else(|| tree.windows().last().copied());
            if space == self.active_space {
                self.tree = tree;
                self.focused = target;
            } else {
                let state = self.spaces.entry(space).or_default();
                state.tree = tree;
                state.focused = target;
            }
            new.retain(|(_, s)| *s != space);
            kept = true;
        }
        kept
    }

    /// Tiles `id` by splitting `target` (or the last window), along the
    /// longer side of `target`'s slot, at the configured ratio.
    /// A window that floated or came from another Space takes the place it
    /// had there instead.
    pub(super) fn tile(&mut self, id: WinId, target: Option<WinId>) {
        if let Some((_, spot)) = self.spots.remove(&id) {
            debug!("tiling window {id} where it was");
            self.tree.insert_at_spot(id, &spot);
            return;
        }
        let (inner, gap, ratio) = (self.inner_area(), self.config.gap, self.config.split_ratio);
        let target = target
            .filter(|t| self.tree.contains(*t))
            .or_else(|| self.tree.windows().last().copied());
        debug!("tiling window {id} next to {target:?}");
        self.tree.insert(id, target, inner, gap, ratio);
    }

    /// The ids of the Spaces set to float. Space numbers count on each
    /// display, so Space 2 set to float is the second of every display.
    pub(super) fn float_space_ids(&mut self) -> HashSet<u64> {
        if self.config.float_spaces.is_empty() {
            return HashSet::new();
        }
        let numbers: Vec<usize> = self
            .config
            .float_spaces
            .iter()
            .filter_map(|s| self.config.space_number(s))
            .collect();
        let mut out = HashSet::new();
        for shown in self.shown_spaces() {
            let spaces = self.backend.display_spaces(shown);
            out.extend(numbers.iter().filter_map(|n| spaces.get(n - 1).copied()));
        }
        out
    }

    /// The Space number and id `space` (a number or a label) stands for, on
    /// the current display: Spaces are numbered from 1 on each display.
    pub(super) fn resolve_space(&mut self, space: &str) -> Result<(usize, u64), String> {
        let current = self.current_space();
        if self.config.space_number(space).is_none() {
            let spaces = self.backend.display_spaces(current);
            let here = spaces.iter().position(|s| *s == current);
            let at = match (space, here) {
                ("next", Some(i)) => Some((i + 1) % spaces.len()),
                ("prev", Some(i)) => Some((i + spaces.len() - 1) % spaces.len()),
                ("recent", _) => {
                    let last = self
                        .previous_space
                        .ok_or("no Space was shown before this one")?;
                    Some(
                        spaces
                            .iter()
                            .position(|s| *s == last)
                            .ok_or("the last Space is not on this display")?,
                    )
                }
                _ => None,
            };
            if let Some(i) = at {
                return Ok((i + 1, spaces[i]));
            }
        }
        let n = self
            .config
            .space_number(space)
            .ok_or_else(|| format!("no Space is labelled '{space}'"))?;
        let id = *self
            .backend
            .display_spaces(current)
            .get(n - 1)
            .ok_or_else(|| format!("there is no Space {n} on this display"))?;
        Ok((n, id))
    }

    /// Floats a newly opened window at the grid cell its app's rule names.
    /// One that cannot be resized keeps its size and is put against the
    /// screen edges the cell touches (centred in it along the others).
    /// Returns whether it was placed.
    pub(super) fn place_by_grid(&mut self, info: &WindowInfo) -> bool {
        let (id, app) = (info.id, info.app.as_str());
        let Some(grid) = self
            .config
            .grid_rules
            .iter()
            .find(|(a, _)| app_matches(a, app))
            .map(|(_, g)| *g)
        else {
            return false;
        };
        let area = self.inner_area();
        let cell = area.grid_cell(grid);
        let frame = if info.tileable {
            cell
        } else {
            area.align_in(cell, info.frame.w, info.frame.h)
        };
        self.floating.insert(id);
        self.mover.halt(id);
        self.backend.update_frame(id, frame, info.frame);
        self.frames.insert(id, frame);
        info!("window {id} of {app} floats at grid {grid:?}: {frame:?}");
        true
    }

    /// Sends a newly opened window to the Space its app's rule names.
    /// Returns whether it went.
    pub(super) fn send_by_rule(&mut self, id: WinId, app: &str) -> bool {
        let Some((space, follow)) = self
            .config
            .space_rules
            .iter()
            .find(|(a, _, _)| app_matches(a, app))
            .map(|(_, s, f)| (s.clone(), *f))
        else {
            return false;
        };
        let (n, sid) = match self.resolve_space(&space) {
            Ok(target) => target,
            Err(e) => {
                warn!("rule space {space} \"{app}\": {e}");
                return false;
            }
        };
        if sid == self.active_space {
            return false;
        }
        let moved = if self.config.rule_carry {
            self.backend.move_to_space(id, sid)
        } else {
            self.backend.place_on_space(id, sid)
        };
        if moved {
            info!("window {id} of {app} sent to Space {n}");
            if follow {
                if let Err(e) = self.backend.show_space(sid) {
                    warn!("could not go to Space {n}: {e}");
                }
                self.keep_focus(id);
            }
            true
        } else {
            warn!("could not send window {id} of {app} to Space {n}");
            false
        }
    }
}

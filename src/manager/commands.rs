//! Running a command.

use super::*;

impl<B: Backend> Manager<B> {
    /// Runs a command. `Reload` and `Quit` are the caller's business.
    pub fn execute(&mut self, cmd: &Command) -> Result<String, String> {
        // The user may have switched windows since the last poll.
        self.sync_focus();
        let focused_result = self
            .focused
            .ok_or_else(|| "no tiled window is focused".to_string());
        let focused = || focused_result.clone();

        match *cmd {
            Command::Focus(dir) => {
                let from = focused()?;
                // At the edge of a display, the next display's windows.
                let to = bsp::neighbor(&self.all_slots(), from, dir)
                    .ok_or("no window in that direction")?;
                self.backend.focus(to);
                self.bring_display_of(to);
                self.focused = Some(to);
                self.warp_to(to);
            }
            Command::Swap(dir) => {
                let from = focused()?;
                let to = bsp::neighbor(&self.all_slots(), from, dir)
                    .ok_or("no window in that direction")?;
                if !self.tree.contains(to) {
                    self.exchange(from, to);
                    self.relayout();
                    self.warp_to(from);
                    return Ok(String::new());
                }
                let mut tree = self.tree.clone();
                tree.swap(from, to);
                self.tree = tree;
                self.warp_to(from);
            }
            Command::Warp(dir) => {
                let from = focused()?;
                // Across the edge of the display: into the next display's
                // layout, next to its window there, or alone on it.
                let next = bsp::neighbor(&self.all_slots(), from, dir);
                let across = match next {
                    Some(to) => self.tiled_space_of(to).filter(|s| *s != self.active_space),
                    None => self.display_toward(dir),
                };
                if let Some(space) = across {
                    if !self.move_to_display(from, space, next, None) {
                        return Err("no window in that direction".into());
                    }
                    self.relayout();
                    self.warp_to(from);
                    return Ok(String::new());
                }
                let to = next.ok_or("no window in that direction")?;
                let (inner, gap, ratio) =
                    (self.inner_area(), self.config.gap, self.config.split_ratio);
                let before: HashMap<WinId, Rect> = self.slots().into_iter().collect();
                let mut tree = self.tree.clone();
                tree.remove(from);
                // The neighbour splits the way it would for a new window
                // (a tall one into top and bottom), and the window keeps
                // the side it came from across that split: from the bottom
                // left, it goes to the bottom.
                tree.insert(from, Some(to), inner, gap, ratio);
                let after: HashMap<WinId, Rect> = tree.layout(inner, gap).into_iter().collect();
                let (fa, ta) = (after[&from], after[&to]);
                let (fc, tc) = (before[&from].center(), before[&to].center());
                let side_by_side = fa.y == ta.y;
                let wants_first = if side_by_side {
                    fc.0 < tc.0
                } else {
                    fc.1 < tc.1
                };
                let is_first = if side_by_side {
                    fa.x < ta.x
                } else {
                    fa.y < ta.y
                };
                if wants_first != is_first {
                    tree.swap(from, to);
                }
                // Already where it would go: the two trade places instead.
                if tree.layout(inner, gap) == self.tree.layout(inner, gap) {
                    tree.swap(from, to);
                }
                if self.zoomed.is_some_and(|(w, _)| w == from || w == to) {
                    self.zoomed = None;
                }
                info!("window {from} warped {dir:?} into window {to}'s place");
                self.tree = tree;
                self.warp_to(from);
            }
            Command::Resize(dir, amount) => {
                let amount = amount.unwrap_or(self.config.resize_step);
                let floating = self
                    .backend
                    .focused_window()
                    .filter(|w| !self.is_tiled_anywhere(*w));
                if let Some(win) = floating {
                    self.resize_floating(win, dir, amount)?;
                    return Ok(String::new());
                }
                let win = focused()?;
                let before = self.slots();
                let unchanged = self.tree.clone();
                let (area, gap) = (self.inner_area(), self.config.gap);
                if !self.tree.resize(win, dir, amount, area, gap) {
                    return Err("nothing to resize in that direction".into());
                }
                if self.slots() == before || self.squeezes_a_window() {
                    self.tree = unchanged;
                    return Err("the border is as far as it goes".into());
                }
                self.remember_fit(unchanged);
            }
            Command::Rotate => {
                self.tree.rotate();
                self.reshape_spots(Reshape::Rotate);
            }
            Command::Flip => {
                let win = focused()?;
                let at = self.tree.split_of(win).ok_or("the window is not split")?;
                self.tree.flip(win);
                self.reshape_spots(Reshape::Flip(at));
            }
            Command::ToggleSplit => {
                let win = focused()?;
                let at = self.tree.split_of(win).ok_or("the window is not split")?;
                self.tree.toggle_split(win);
                self.reshape_spots(Reshape::ToggleSplit(at));
            }
            Command::Balance => self.tree.equalize(self.config.split_ratio),
            Command::BalanceArea => self.tree.balance(),
            Command::Zoom(zoom) => {
                // A floating window has no split: it covers the screen, and
                // goes back to where it was.
                let float = self
                    .backend
                    .focused_window()
                    .filter(|w| self.movable.contains(w) && !self.is_tiled_anywhere(*w));
                if let Some(win) = float {
                    match self.float_zooms.remove(&win) {
                        Some(before) => self.glide(win, before),
                        None => {
                            let now = self
                                .heading_of(win)
                                .ok_or("the focused window is not managed")?;
                            self.float_zooms.insert(win, now);
                            self.glide(win, self.inner_area_around(now));
                        }
                    }
                    return Ok(String::new());
                }
                let win = focused()?;
                if self.zoomed == Some((win, zoom)) {
                    self.zoomed = None;
                } else {
                    if zoom == Zoom::Parent
                        && self
                            .tree
                            .parent_rect(win, self.inner_area(), self.config.gap)
                            .is_none()
                    {
                        return Err("the window is not split".into());
                    }
                    self.zoomed = Some((win, zoom));
                    // Over the others, which stay where they are.
                    self.backend.focus(win);
                }
            }
            Command::ToggleFloat => {
                let win = self
                    .backend
                    .focused_window()
                    .or(self.focused)
                    .ok_or("no window is focused")?;
                self.remember_spot(self.active_space, win);
                if self.tree.remove(win) {
                    self.floating.insert(win);
                    self.mover.halt(win);
                    self.focused = self.tree.windows().last().copied();
                    info!("window {win} floating");
                } else {
                    if self.float_space_ids().contains(&self.active_space) {
                        return Err(
                            "this Space floats; tile it with `cberry layout <space> bsp`".into(),
                        );
                    }
                    self.tile(win, self.focused);
                    self.floating.remove(&win);
                    self.focused = Some(win);
                    info!("window {win} tiled");
                }
            }
            Command::ToggleFloatAt(grid) => {
                let win = self
                    .backend
                    .focused_window()
                    .or(self.focused)
                    .ok_or("no window is focused")?;
                return if self.is_tiled_anywhere(win) {
                    self.execute(&Command::Grid(grid))
                } else {
                    self.execute(&Command::ToggleFloat)
                };
            }
            Command::Grid(grid) => {
                let win = self
                    .backend
                    .focused_window()
                    .or(self.focused)
                    .ok_or("no window is focused")?;
                let now = self
                    .heading_of(win)
                    .ok_or("the focused window is not managed")?;
                let area = self.inner_area_around(now);
                let cell = area.grid_cell(grid);
                // One that cannot be resized keeps its size, as with a rule.
                let frame = if self.manageable.contains(&win) {
                    cell
                } else {
                    area.align_in(cell, now.w, now.h)
                };
                self.remember_spot(self.active_space, win);
                if self.tree.remove(win) {
                    self.focused = self.tree.windows().last().copied();
                }
                self.floating.insert(win);
                self.float_zooms.remove(&win);
                self.glide(win, frame);
                info!("window {win} floats at grid {grid:?}: {frame:?}");
            }
            Command::RaiseFloating => {
                let focused_now = self.backend.focused_window();
                let mut floats: Vec<WinId> = self
                    .frames
                    .keys()
                    .copied()
                    .filter(|id| !self.is_tiled_anywhere(*id))
                    .filter(|id| {
                        self.floating.contains(id)
                            || self.apps.get(id).is_some_and(|app| {
                                self.config.float_apps.iter().any(|a| app_matches(a, app))
                            })
                    })
                    .collect();
                if floats.is_empty() {
                    return Err("no floating windows on this Space".into());
                }
                // Stable order; the focused one last, so it ends on top and
                // keeps the keyboard.
                floats.sort_unstable();
                floats.sort_by_key(|id| Some(*id) == focused_now);
                for &id in &floats {
                    self.backend.focus(id);
                }
                return Ok(String::new());
            }
            Command::Retile => {
                self.frames.clear();
                self.refresh();
                self.relayout();
            }
            Command::Query => return Ok(self.describe()),
            Command::QueryJson => return Ok(self.describe_json()),
            Command::QuerySpaces => return Ok(self.describe_spaces()),
            Command::DaemonVersion => return Ok(format!("{}\n", env!("CARGO_PKG_VERSION"))),
            Command::Bind(None) => {
                let mut out = String::new();
                for line in &self.config.hotkeys {
                    out.push_str(line);
                    out.push('\n');
                }
                return Ok(out);
            }
            Command::Bind(Some(ref line)) => {
                let mut lines = self.config.hotkeys.clone();
                lines.push(line.clone());
                crate::hotkeys::check(line)?;
                let mut config = self.config.clone();
                config.hotkeys = lines;
                self.set_config(config);
                return Ok(String::new());
            }
            Command::Config { ref key, ref args } => {
                if args.is_empty() {
                    return self.config.get(key).map(|v| v + "\n");
                }
                let mut config = self.config.clone();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                config.set(key, &args)?;
                self.set_config(config);
                return Ok(String::new());
            }
            Command::Rule { float, ref app } => {
                let mut config = self.config.clone();
                config.set_float_app(app, float);
                self.set_config(config);
                return Ok(String::new());
            }
            Command::Label(None) => {
                let current = self.current_space();
                let spaces = self.backend.display_spaces(current);
                let float_spaces = self.float_space_ids();
                let mut out = String::new();
                for (i, sid) in spaces.iter().enumerate() {
                    let n = i + 1;
                    let label = self.config.labels.get(&n).map_or("-", String::as_str);
                    let floats = if float_spaces.contains(sid) {
                        "\tfloat"
                    } else {
                        ""
                    };
                    let here = if *sid == current { "\tcurrent" } else { "" };
                    out.push_str(&format!("{n}\t{label}{floats}{here}\n"));
                }
                return Ok(out);
            }
            Command::Label(Some((n, ref name))) => {
                self.config.set_label(n, name);
                return Ok(String::new());
            }
            Command::SpaceRule {
                ref space,
                ref app,
                follow,
            } => {
                self.config.set_space_rule(app, space, follow);
                return Ok(String::new());
            }
            Command::Scratchpad {
                ref name,
                ref app,
                grid,
            } => {
                self.config.set_scratchpad(name, app, grid);
                return Ok(String::new());
            }
            Command::ScratchpadToggle(ref name) => {
                let Some((_, app, grid)) = self
                    .config
                    .scratchpads
                    .iter()
                    .find(|(n, _, _)| n == name)
                    .cloned()
                else {
                    return Err(format!("no scratchpad is called '{name}'"));
                };
                let Some(win) = self.scratchpad_window(name, &app) else {
                    self.scratch_starting = Some(name.clone());
                    self.scratch_before = self.backend.focused_window();
                    self.backend.launch_app(&app)?;
                    return Ok(String::new());
                };
                self.scratch_windows.insert(name.clone(), win);
                if self.backend.focused_window() == Some(win) && self.stack.contains(&win) {
                    self.hide_scratchpad(win);
                } else {
                    self.show_scratchpad(win, grid);
                }
                return Ok(String::new());
            }
            Command::GridRule { grid, ref app } => {
                self.config.set_grid_rule(app, grid);
                return Ok(String::new());
            }
            Command::BorderRadiusRule { radius, ref app } => {
                self.config.set_border_radius_rule(app, radius);
                return Ok(String::new());
            }
            Command::Send(ref space) => {
                let win = self
                    .backend
                    .focused_window()
                    .ok_or("no window is focused")?;
                let (n, sid) = self.resolve_space(space)?;
                if sid == self.active_space {
                    return Err(format!("the window is already on Space {n}"));
                }
                if !self.backend.move_to_space(win, sid) {
                    return Err(format!("macOS would not move the window to Space {n}"));
                }
                info!("window {win} sent to Space {n}");
                self.sent = Some((win, sid, std::time::Instant::now()));
                // Its neighbours fill the gap; it joins that Space's layout.
                self.refresh();
                if self.active_space == sid {
                    // Taken there along with it.
                    self.backend.focus(win);
                } else {
                    if self.focused.is_none() {
                        self.focused = self.tree.windows().first().copied();
                    }
                    if let Some(next) = self.focused {
                        self.backend.focus(next);
                    }
                }
                return Ok(String::new());
            }
            Command::SendDisplay(target) => {
                let win = focused()?;
                let space = self.resolve_display(target)?;
                if space == self.active_space {
                    return Err("the window is already on that display".into());
                }
                self.move_to_display(win, space, None, None);
                self.relayout();
                self.warp_to(win);
                return Ok(String::new());
            }
            Command::Layout { ref space, float } => {
                let (n, _) = self.resolve_space(space)?;
                self.config.set_float_space(space, float);
                info!("Space {n} {}", if float { "floats" } else { "is tiled" });
                // Lets go of the windows, or tiles them, right away.
                self.refresh();
            }
            Command::Space(ref space) => {
                let (_, sid) = self.resolve_space(space)?;
                if sid != self.current_space() {
                    self.backend.show_space(sid)?;
                }
                if let Some((win, _, _)) = self
                    .sent
                    .take()
                    .filter(|(_, to, at)| *to == sid && at.elapsed() < FOLLOW_SENT)
                {
                    self.keep_focus(win);
                }
                return Ok(String::new());
            }
            Command::Reload | Command::Quit => return Err("handled by the daemon".into()),
        }
        self.relayout();
        Ok(String::new())
    }
}

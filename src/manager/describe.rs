//! Describing the state for `cberry query`.

use super::*;

impl<B: Backend> Manager<B> {
    /// The windows as a JSON array, in the order of [`Self::describe`].
    pub fn describe_json(&self) -> String {
        let mut ids: Vec<WinId> = self.frames.keys().copied().collect();
        ids.sort_unstable();
        let windows: Vec<String> = ids
            .into_iter()
            .map(|id| {
                let f = self.mover.heading(id).unwrap_or(self.frames[&id]);
                let app = self.apps.get(&id).map_or("?", String::as_str);
                format!(
                    "{{\"id\":{id},\"app\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\
                     \"state\":\"{}\",\"focused\":{}}}",
                    json_string(app),
                    f.x,
                    f.y,
                    f.w,
                    f.h,
                    self.window_state(id),
                    self.focused == Some(id)
                )
            })
            .collect();
        format!("[{}]\n", windows.join(","))
    }

    /// The Spaces of the current display as a JSON array, in Mission Control
    /// order. `windows` counts the tiled ones.
    pub(super) fn describe_spaces(&mut self) -> String {
        let current = self.current_space();
        let float_spaces = self.float_space_ids();
        let spaces: Vec<String> = self
            .backend
            .display_spaces(current)
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let index = i + 1;
                let label = self
                    .config
                    .labels
                    .get(&index)
                    .map_or("null".to_string(), |l| json_string(l));
                let windows = if id == self.active_space {
                    self.tree.windows().len()
                } else {
                    self.spaces.get(&id).map_or(0, |s| s.tree.windows().len())
                };
                format!(
                    "{{\"index\":{index},\"label\":{label},\"focused\":{},\"float\":{},\
                     \"windows\":{windows}}}",
                    id == current,
                    float_spaces.contains(&id)
                )
            })
            .collect();
        format!("[{}]\n", spaces.join(","))
    }

    /// `zoomed`, `tiled` or `floating`.
    pub(super) fn window_state(&self, id: WinId) -> &'static str {
        if self.zoomed.is_some_and(|(w, _)| w == id) {
            "zoomed"
        } else if self.is_tiled_anywhere(id) {
            "tiled"
        } else {
            "floating"
        }
    }

    /// One line per window: `id app x,y wxh [tiled|floating] [focused]`.
    pub fn describe(&self) -> String {
        let mut ids: Vec<WinId> = self.frames.keys().copied().collect();
        ids.sort_unstable();
        let mut out = String::new();
        for id in ids {
            let f = self.mover.heading(id).unwrap_or(self.frames[&id]);
            let state = self.window_state(id);
            let focus = if self.focused == Some(id) {
                " focused"
            } else {
                ""
            };
            let app = self.apps.get(&id).map_or("?", String::as_str);
            // Which `cberry rule float` floats the window, so a rule that
            // does or does not match is easy to see.
            let rule = if state == "floating" {
                self.config
                    .float_apps
                    .iter()
                    .find(|r| app_matches(r, app))
                    .map(|r| format!("\trule: {r}"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            out.push_str(&format!(
                "{id}\t{app}\t{},{} {}x{}\t{state}{focus}{rule}\n",
                f.x, f.y, f.w, f.h
            ));
        }
        out
    }
}

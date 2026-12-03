use super::*;
use crate::geometry::{Direction, Padding};
use crate::platform::WindowInfo;

#[derive(Default)]
pub struct MockBackend {
    pub windows: Vec<WindowInfo>,
    pub focused: Option<WinId>,
    pub area: Rect,
    pub focus_calls: Vec<WinId>,
    pub hidden: Vec<(WinId, bool)>,
    pub overview: bool,
    pub launched: Vec<String>,
    pub mouse: bool,
    pub cursor: (f32, f32),
    pub overlay: Option<Overlay>,
    pub overlay_changes: usize,
    /// The Space each window is on (new windows open on the active one).
    pub space_of: HashMap<WinId, u64>,
    pub active: u64,
    pub minimised: HashSet<WinId>,
    /// Simulates the switch animation: the screen still shows this Space.
    pub screen_space: Option<u64>,
    pub events: Vec<WindowEvent>,
    /// Windows that refuse to get smaller than this, like real apps.
    pub min: HashMap<WinId, (i32, i32)>,
    /// The gesture modifier cberry asked for.
    pub modifier: Option<Modifier>,
    /// Modifier keys held down.
    pub held: Vec<Modifier>,
    /// The button held with the modifier, reported only while the
    /// modifier is set, like the real event tap.
    pub gesture: Option<MouseButton>,
    pub warps: Vec<(f32, f32)>,
    /// The Spaces of the display, in order; empty means just `active`.
    pub spaces: Vec<u64>,
    /// An open menu, in front of every window.
    pub menu: Option<Rect>,
    /// Spotlight (or the like) is open.
    pub panel: bool,
    /// Every window a frame was written to, in order.
    pub writes: Vec<WinId>,
    /// Whether each write was a frame in the middle of an animation.
    pub in_flight: Vec<bool>,
    /// Windows shown on every Space, as "Assign to: All Desktops".
    pub sticky: HashSet<WinId>,
    /// Windows fading out as they close: still listed, not on screen.
    pub fading: HashSet<WinId>,
    /// The display's refresh rate, if known.
    pub frame_rate: Option<f64>,
    /// Displays with their Spaces; empty means one, `area` showing
    /// `active`.
    pub displays: Vec<Display>,
    /// The Spaces of each display, in order; empty means `spaces`.
    pub display_spaces: Vec<Vec<u64>>,
    /// Windows only reach another Space with the user along, by the
    /// title bar, as on recent macOS.
    pub carries: bool,
    pub border: Option<Border>,
    pub border_calls: usize,
    pub swiping: bool,
    pub server_frames: HashMap<WinId, Rect>,
    /// macOS keeps room for a Dock that hides itself.
    pub dock_stuck: bool,
    /// Apps keep windows above this, as they do while macOS keeps room for
    /// the Dock.
    pub max_bottom: Option<i32>,
}

impl MockBackend {
    pub fn open(&mut self, id: WinId, app: &str) {
        self.windows.push(WindowInfo {
            id,
            frame: Rect::new(100, 100, 300, 200),
            app: app.into(),
            tileable: true,
            movable: true,
        });
        self.space_of.insert(id, self.active);
        self.focused = Some(id);
    }
    pub fn close(&mut self, id: WinId) {
        self.windows.retain(|w| w.id != id);
    }
    pub fn frame(&self, id: WinId) -> Rect {
        self.windows.iter().find(|w| w.id == id).unwrap().frame
    }
}

impl Backend for MockBackend {
    fn windows(&mut self) -> Vec<WindowInfo> {
        let shown: Vec<u64> = if self.displays.is_empty() {
            vec![self.screen_space.unwrap_or(self.active)]
        } else {
            self.displays.iter().map(|d| d.space).collect()
        };
        self.windows
            .iter()
            .filter(|w| {
                shown.contains(&self.space_of.get(&w.id).copied().unwrap_or(0))
                    || self.sticky.contains(&w.id)
            })
            .filter(|w| !self.fading.contains(&w.id))
            .filter(|w| !self.minimised.contains(&w.id))
            .cloned()
            .collect()
    }
    fn active_space(&mut self) -> u64 {
        self.active
    }
    fn take_events(&mut self) -> Vec<WindowEvent> {
        std::mem::take(&mut self.events)
    }
    fn alive_windows(&mut self) -> Option<HashSet<WinId>> {
        Some(self.windows.iter().map(|w| w.id).collect())
    }
    fn window_spaces(&mut self, ids: &[WinId]) -> HashMap<WinId, u64> {
        ids.iter()
            .filter(|id| self.windows.iter().any(|w| w.id == **id))
            .filter(|id| !self.minimised.contains(id))
            .map(|&id| (id, self.space_of.get(&id).copied().unwrap_or(0)))
            .collect()
    }
    fn focused_window(&mut self) -> Option<WinId> {
        self.focused
    }
    fn tiling_area(&mut self) -> Rect {
        self.area
    }
    fn displays(&mut self) -> Vec<Display> {
        if self.displays.is_empty() {
            vec![Display {
                frame: self.area,
                area: self.area,
                space: self.active,
            }]
        } else {
            self.displays.clone()
        }
    }
    fn set_frame(&mut self, id: WinId, frame: Rect) {
        let (min_w, min_h) = self.min.get(&id).copied().unwrap_or((0, 0));
        self.writes.push(id);
        self.in_flight.push(false);
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            let mut h = frame.h.max(min_h);
            if let Some(bottom) = self.max_bottom {
                h = h.min(bottom - frame.y);
            }
            w.frame = Rect::new(frame.x, frame.y, frame.w.max(min_w), h);
        }
    }
    fn dock_stuck(&mut self) -> bool {
        self.dock_stuck
    }
    fn mouse_down(&mut self) -> bool {
        self.mouse
    }
    fn set_mouse_modifier(&mut self, modifier: Option<Modifier>) {
        self.modifier = modifier;
    }
    fn modifier_held(&mut self, modifier: Modifier) -> bool {
        self.held.contains(&modifier)
    }
    fn spaces(&mut self) -> Vec<u64> {
        if self.spaces.is_empty() {
            vec![self.active]
        } else {
            self.spaces.clone()
        }
    }
    fn switch_to_space(&mut self, n: usize) -> Result<(), String> {
        let space = *self.spaces().get(n - 1).ok_or("no such Space")?;
        self.active = space;
        Ok(())
    }
    fn display_spaces(&mut self, shown: u64) -> Vec<u64> {
        self.display_spaces
            .iter()
            .find(|l| l.contains(&shown))
            .cloned()
            .unwrap_or_else(|| self.spaces())
    }
    fn show_space(&mut self, space: u64) -> Result<(), String> {
        let Some(i) = self.display_spaces.iter().position(|l| l.contains(&space)) else {
            let n = self
                .spaces()
                .iter()
                .position(|s| *s == space)
                .ok_or("no such Space")?;
            return self.switch_to_space(n + 1);
        };
        self.displays[i].space = space;
        if i == 0 {
            self.active = space;
        }
        Ok(())
    }
    fn move_to_space(&mut self, id: WinId, space: u64) -> bool {
        let known = self.spaces().contains(&space)
            || self.display_spaces.iter().any(|l| l.contains(&space));
        if !known {
            return false;
        }
        self.space_of.insert(id, space);
        if self.carries {
            self.active = space;
        }
        true
    }
    fn place_on_space(&mut self, id: WinId, space: u64) -> bool {
        !self.carries && self.move_to_space(id, space)
    }
    fn warp_cursor(&mut self, x: f32, y: f32) {
        self.cursor = (x, y);
        self.warps.push((x, y));
    }
    fn covered_at(&mut self, x: f32, y: f32) -> bool {
        self.menu.is_some_and(|m| m.contains_point(x, y))
    }
    fn front_window_at(&mut self, x: f32, y: f32) -> Option<WinId> {
        self.windows
            .iter()
            .find(|w| w.frame.contains_point(x, y))
            .map(|w| w.id)
    }
    fn panel_has_focus(&mut self) -> bool {
        self.panel
    }
    fn mouse_gesture(&mut self) -> Option<MouseButton> {
        self.gesture.filter(|_| self.modifier.is_some())
    }
    fn cursor(&mut self) -> Option<(f32, f32)> {
        Some(self.cursor)
    }
    fn window_frame(&mut self, id: WinId) -> Option<Rect> {
        self.windows.iter().find(|w| w.id == id).map(|w| w.frame)
    }
    fn server_frame(&mut self, id: WinId) -> Option<Rect> {
        self.server_frames.get(&id).copied()
    }
    fn space_swiping(&mut self) -> bool {
        self.swiping
    }
    fn show_border(&mut self, border: Option<Border>) {
        self.border = border;
        self.border_calls += 1;
    }
    fn show_overlay(&mut self, overlay: Option<Overlay>) {
        self.overlay = overlay;
        self.overlay_changes += 1;
    }
    fn frame_rate(&mut self) -> Option<f64> {
        self.frame_rate
    }
    fn animate_frame(&mut self, id: WinId, frame: Rect, _prev: Rect) {
        self.set_frame(id, frame);
        *self.in_flight.last_mut().unwrap() = true;
    }
    fn focus(&mut self, id: WinId) {
        self.focus_calls.push(id);
        self.focused = Some(id);
    }
    fn overview_open(&mut self) -> bool {
        self.overview
    }
    fn set_app_hidden(&mut self, id: WinId, hidden: bool) {
        self.hidden.push((id, hidden));
        if hidden && self.focused == Some(id) {
            self.focused = None;
        }
    }
    fn launch_app(&mut self, app: &str) -> Result<(), String> {
        self.launched.push(app.to_string());
        Ok(())
    }
}

fn manager(animation_duration: f64) -> Manager<MockBackend> {
    let backend = MockBackend {
        area: Rect::new(0, 25, 1000, 600),
        ..Default::default()
    };
    let config = Config {
        gap: 10,
        padding: Padding::default(),
        animation_duration,
        ..Config::default()
    };
    Manager::new(backend, config)
}

fn settle(m: &mut Manager<MockBackend>) {
    for _ in 0..1000 {
        m.tick(1.0 / 60.0);
        if !m.is_animating() {
            return;
        }
    }
    panic!("animations never settled");
}

#[test]
fn new_windows_are_tiled_and_animated() {
    let mut m = manager(0.42);
    m.backend.open(1, "Terminal");
    m.refresh();
    assert!(m.is_animating());
    m.tick(1.0 / 60.0);
    // Partway there after one frame.
    assert_ne!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    settle(&mut m);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));

    m.backend.open(2, "Safari");
    m.refresh();
    settle(&mut m);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn closing_gives_space_back() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    m.backend.close(2);
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    assert_eq!(m.tree().len(), 1);
}

#[test]
fn new_window_splits_focused_one() {
    let mut m = manager(0.0);
    for id in 1..=3 {
        m.backend.open(id, "a");
        m.refresh();
    }
    // 1 | (2 / 3). Focus 1, then open 4: it must split 1, not 3.
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.open(4, "a");
    m.refresh();
    assert_eq!(m.backend().frame(1).h, 295);
    assert_eq!(m.backend().frame(4).x, 0);
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
}

/// Opens `n` windows of `app`, each refusing to be smaller than `min`,
/// letting cberry see each one settle.
fn open_many(m: &mut Manager<MockBackend>, first: WinId, n: u32, app: &str, min: (i32, i32)) {
    for id in first..first + n {
        m.backend.open(id, app);
        m.backend.min.insert(id, min);
        for _ in 0..3 {
            m.refresh();
            settle(m);
        }
    }
}

/// No two tiled windows overlap, and every window is on screen.
fn assert_tidy(m: &Manager<MockBackend>) {
    let area = Rect::new(0, 25, 1000, 600);
    let tiled = m.tree().windows();
    for w in &m.backend().windows {
        let f = w.frame;
        assert!(
            f.x >= area.x
                && f.y >= area.y
                && f.max_x() <= area.max_x()
                && f.max_y() <= area.max_y(),
            "window {} off screen: {f:?}",
            w.id
        );
    }
    for (id, slot) in m.targets() {
        assert_eq!(m.backend().frame(id), slot, "window {id} fills its slot");
    }
    for (i, a) in tiled.iter().enumerate() {
        for b in &tiled[i + 1..] {
            let (fa, fb) = (m.backend().frame(*a), m.backend().frame(*b));
            let apart = fa.max_x() <= fb.x
                || fb.max_x() <= fa.x
                || fa.max_y() <= fb.y
                || fb.max_y() <= fa.y;
            assert!(apart, "windows {a} and {b} overlap: {fa:?} {fb:?}");
        }
    }
}

#[test]
fn new_windows_stay_in_the_part_of_the_screen_they_split() {
    let mut m = manager(0.0);
    // One window on the left, two on the right: the bottom right one
    // has a quarter of the screen.
    open_many(&mut m, 1, 1, "Safari", (0, 0));
    open_many(&mut m, 2, 1, "Notes", (0, 0));
    open_many(&mut m, 3, 1, "Notes", (0, 0));
    let quarter = m.backend().frame(3);
    assert_eq!(quarter, Rect::new(505, 330, 495, 295));
    let (safari, notes) = (m.backend().frame(1), m.backend().frame(2));
    // Terminals opened from there split only that quarter.
    for id in 4..7 {
        open_many(&mut m, id, 1, "Terminal", (200, 100));
    }
    assert_eq!(m.backend().frame(1), safari, "the left side is untouched");
    assert_eq!(m.backend().frame(2), notes, "the top right is untouched");
    let tiled = m.tree().windows();
    assert_eq!(tiled.len(), 6, "all tiled: {tiled:?}");
    // Their slots, that is: a Terminal too big for its slot sticks out.
    for (id, f) in m.slots().into_iter().filter(|(w, _)| *w > 2) {
        assert!(
            f.x >= quarter.x
                && f.y >= quarter.y
                && f.max_x() <= quarter.max_x()
                && f.max_y() <= quarter.max_y(),
            "window {id} left the quarter: {f:?}"
        );
    }
}

#[test]
fn a_window_rounding_its_size_up_a_little_stays_tiled() {
    let mut m = manager(0.0);
    open_many(&mut m, 1, 1, "Safari", (0, 0));
    open_many(&mut m, 2, 1, "Terminal", (0, 0));
    // Halves of 295 points: the Terminals keep 297, as a text grid
    // rounds. Less than half the 10 point gap.
    m.backend.min.insert(2, (0, 297));
    open_many(&mut m, 3, 1, "Terminal", (0, 297));
    assert!(m.tree().contains(3));
    let (two, three) = (m.backend().frame(2), m.backend().frame(3));
    assert_eq!(two.h, 297);
    assert!(two.max_y() < three.y, "a gap is left: {two:?} {three:?}");
    // And the next Terminal is not taken to be too big for a half.
    open_many(&mut m, 4, 1, "Terminal", (0, 0));
    assert!(m.tree().contains(4));
}

#[test]
fn float_apps_are_skipped() {
    let mut m = manager(0.0);
    m.backend.open(1, "Calculator");
    m.refresh();
    assert!(m.tree().is_empty());
    assert_eq!(m.backend().frame(1), Rect::new(100, 100, 300, 200));
}

#[test]
fn float_rules_match_app_names_with_invisible_characters() {
    // WhatsApp reports its name with a left-to-right mark in front.
    let mut m = manager(0.0);
    let mut config = Config::default();
    config.set_float_app("WhatsApp", true);
    m.set_config(config);
    m.backend.open(1, "\u{200e}WhatsApp");
    m.refresh();
    assert!(m.tree().is_empty());
}

#[test]
fn regex_float_rules_float_matching_windows() {
    let mut m = manager(0.0);
    m.backend.open(1, "Webex");
    m.backend.open(2, "Safari");
    m.refresh();
    assert_eq!(m.tree().len(), 2);
    // A rule added at runtime floats the windows already tiled.
    m.execute(&Command::Rule {
        float: true,
        app: "/Webex/".into(),
    })
    .unwrap();
    assert!(!m.tree().contains(1));
    assert!(m.tree().contains(2));
    // And windows opened later.
    m.backend.open(3, "Cisco Webex Meetings");
    m.refresh();
    assert!(!m.tree().contains(3));
    let q = m.describe();
    assert!(
        q.contains("Cisco Webex Meetings\t") && q.contains("rule: /Webex/"),
        "{q}"
    );
    assert!(
        !q.lines()
            .any(|l| l.contains("Safari") && l.contains("rule:")),
        "{q}"
    );
    // Taking the rule back tiles them again.
    m.execute(&Command::Rule {
        float: false,
        app: "/Webex/".into(),
    })
    .unwrap();
    m.refresh();
    assert!(m.tree().contains(1) && m.tree().contains(3));
}

#[test]
fn plain_rules_with_regex_characters_match_exactly() {
    let mut m = manager(0.0);
    let mut config = Config::default();
    config.set_float_app("Code (Insiders)", true);
    m.set_config(config);
    m.backend.open(1, "Code (Insiders)");
    m.backend.open(2, "Code Insiders");
    m.refresh();
    assert!(!m.tree().contains(1));
    assert!(m.tree().contains(2));
}

#[test]
fn commands() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    m.backend.focused = Some(1);

    m.execute(&Command::Focus(Direction::Right)).unwrap();
    assert_eq!(m.backend().focus_calls, vec![2]);
    assert!(m.execute(&Command::Focus(Direction::Right)).is_err());

    m.execute(&Command::Swap(Direction::Left)).unwrap();
    assert_eq!(m.backend().frame(2).x, 0);

    m.execute(&Command::Resize(Direction::Right, Some(0.1)))
        .unwrap();
    assert_eq!(m.backend().frame(2).w, 594);

    m.execute(&Command::Balance).unwrap();
    assert_eq!(m.backend().frame(2).w, 495);

    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree().len(), 1);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    // Floating windows stay floating across polls.
    m.refresh();
    assert_eq!(m.tree().len(), 1);
    m.backend.focused = Some(2);
    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree().len(), 2);

    let q = m.describe();
    assert!(q.contains("1\ta\t") && q.contains("2\tb\t"), "{q}");
}

#[test]
fn zoom_covers_the_screen_and_toggles_back() {
    let mut m = manager(0.0);
    for id in [1, 2, 3] {
        m.backend.open(id, "a");
        m.refresh();
    }
    let before: Vec<Rect> = [1, 2, 3].map(|id| m.backend().frame(id)).into();
    let full = m.inner_area();

    m.backend.focused = Some(3);
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert_eq!(m.backend().frame(3), full);
    // The others are left alone, and the zoomed one is brought forward.
    assert_eq!(m.backend().frame(1), before[0]);
    assert_eq!(m.backend().frame(2), before[1]);
    assert_eq!(m.backend().focus_calls.last(), Some(&3));
    // Polls keep it zoomed.
    m.refresh();
    assert_eq!(m.backend().frame(3), full);
    assert!(m.describe().contains("zoomed"));

    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert_eq!(m.backend().frame(3), before[2]);
}

#[test]
fn zoom_parent_covers_the_split() {
    let mut m = manager(0.0);
    for id in [1, 2, 3] {
        m.backend.open(id, "a");
        m.refresh();
    }
    let (two, three) = (m.backend().frame(2), m.backend().frame(3));
    m.backend.focused = Some(3);
    m.execute(&Command::Zoom(Zoom::Parent)).unwrap();
    assert_eq!(
        m.backend().frame(3),
        Rect::new(two.x, two.y, two.w, three.max_y() - two.y)
    );
    // Switching to fullscreen replaces the parent zoom.
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert_eq!(m.backend().frame(3), m.inner_area());
}

#[test]
fn resizing_the_zoomed_window_by_mouse_unzooms_it() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.open(2, "a");
    m.refresh();
    let slots = m.slots();
    m.backend.focused = Some(2);
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    let full = m.inner_area();
    drag(&mut m, 2, Rect::new(full.x, full.y, full.w - 200, full.h));
    assert!(m.zoomed.is_none());
    assert_eq!(m.slots(), slots, "the tree must not change");
    assert_eq!(m.backend().frame(2), slots[1].1);
}

#[test]
fn a_click_focuses_even_when_the_system_lags() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.open(2, "a");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    // Click window 2; the system keeps saying 1 has focus.
    m.backend.cursor = m.backend().frame(2).center();
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.mouse = false;
    m.track_pointer();
    m.refresh();
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert_eq!(m.backend().frame(2), m.inner_area());
    assert_ne!(m.backend().frame(1), m.inner_area());
    // A real change reported by the system still counts.
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    m.backend.focused = None;
    m.refresh();
    m.backend.focused = Some(1);
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert_eq!(m.backend().frame(1), m.inner_area());
}

#[test]
fn a_click_on_a_zoomed_window_focuses_it_not_the_one_behind() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.open(2, "a");
    m.refresh();
    m.backend.focused = Some(2);
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    // Over window 1's slot, but window 2 covers it.
    m.backend.cursor = m.slots()[0].1.center();
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.mouse = false;
    m.track_pointer();
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    assert!(m.zoomed.is_none(), "the zoom toggles off for window 2");
}

#[test]
fn closing_the_zoomed_window_ends_the_zoom() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.open(2, "a");
    m.refresh();
    m.backend.focused = Some(2);
    m.execute(&Command::Zoom(Zoom::Fullscreen)).unwrap();
    m.backend.close(2);
    m.refresh();
    assert_eq!(m.backend().frame(1), m.inner_area());
    assert!(m.zoomed.is_none());
    // A lone window has no split to zoom into.
    m.backend.focused = Some(1);
    assert!(m.execute(&Command::Zoom(Zoom::Parent)).is_err());
}

#[test]
fn retarget_during_animation_is_smooth() {
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.refresh();
    settle(&mut m);
    m.backend.open(2, "b");
    m.refresh();
    for _ in 0..3 {
        m.tick(1.0 / 60.0);
    }
    let mid = m.backend().frame(1);
    m.backend.close(2);
    m.refresh();
    m.tick(1.0 / 60.0);
    let next = m.backend().frame(1);
    // It brakes first, then turns: no jump either way.
    assert!((next.w - mid.w).abs() < 60, "{mid:?} -> {next:?}");
    for _ in 0..12 {
        m.tick(1.0 / 60.0);
    }
    assert!(m.backend().frame(1).w > mid.w, "turned around");
    settle(&mut m);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
}

/// Simulates the user dragging window `id` to `frame` with the mouse,
/// grabbing it at its centre and letting go at the centre of `frame`.
fn drag(m: &mut Manager<MockBackend>, id: WinId, frame: Rect) {
    m.backend.cursor = m.backend.frame(id).center();
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(id, frame);
    m.backend.cursor = frame.center();
    m.track_pointer();
    m.refresh(); // a poll mid-drag must not fight the user
    m.track_pointer();
    assert_eq!(m.backend().frame(id), frame);
    m.backend.mouse = false;
    m.track_pointer();
    settle(m);
}

/// Three windows: Terminal (1) over Finder (3) on the left, Claude (2) on the right.
fn three_windows() -> Manager<MockBackend> {
    let mut m = manager(0.42);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Claude");
    m.refresh();
    settle(&mut m);
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.open(3, "Finder");
    m.refresh();
    settle(&mut m);
    m
}

#[test]
fn dragging_onto_a_window_swaps_with_it() {
    let mut m = three_windows();
    let (claude, finder) = (m.backend().frame(2), m.backend().frame(3));
    assert_eq!(finder, Rect::new(0, 330, 495, 295));

    // Grab Claude by its title bar and carry it over Finder.
    m.backend.cursor = (700.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(2, Rect::new(300, 300, 495, 600));
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();
    // Finder is highlighted, in its slot, with the configured colour.
    let overlay = m.backend().overlay.expect("highlight over Finder");
    assert_eq!(overlay.rect, finder);
    assert_eq!(overlay.above, 3);
    assert_eq!(overlay.color, m.config().drag_color);

    // Moving within the same target does not redraw the highlight.
    let changes = m.backend().overlay_changes;
    m.backend.cursor = (210.0, 410.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay_changes, changes);

    // Over Terminal instead.
    m.backend.cursor = (200.0, 100.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay.unwrap().above, 1);
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();

    // Drop: the highlight goes away and the two swap, animated.
    m.backend.mouse = false;
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    assert!(m.is_animating());
    m.tick(1.0 / 60.0);
    let mid = m.backend().frame(2);
    assert!(
        mid.x < 300 && mid.x > 0,
        "slides from the drop point: {mid:?}"
    );
    settle(&mut m);
    assert_eq!(m.backend().frame(2), finder);
    assert_eq!(m.backend().frame(3), claude);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 295));
}

#[test]
fn dropping_on_its_own_slot_returns_the_window() {
    let mut m = three_windows();
    let before = m.tree().clone();
    let claude = m.backend().frame(2);
    m.backend.cursor = (700.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(2, Rect::new(540, 60, 495, 600));
    m.backend.cursor = (740.0, 70.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    m.backend.mouse = false;
    m.track_pointer();
    settle(&mut m);
    assert_eq!(m.backend().frame(2), claude);
    assert_eq!(m.tree(), &before);
}

#[test]
fn drag_swap_can_be_turned_off() {
    let mut m = three_windows();
    m.execute(&Command::parse("config drag_swap off").unwrap())
        .unwrap();
    let claude = m.backend().frame(2);
    m.backend.cursor = (700.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(2, Rect::new(300, 300, 495, 600));
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay_changes, 0);
    m.backend.mouse = false;
    m.track_pointer();
    settle(&mut m);
    assert_eq!(m.backend().frame(2), claude, "snaps back, no swap");
}

#[test]
fn resizing_never_shows_the_highlight() {
    let mut m = three_windows();
    // Drag Claude's left edge over Finder's area.
    drag(&mut m, 2, Rect::new(300, 25, 700, 600));
    assert_eq!(m.backend().overlay_changes, 0);
    assert_eq!(m.backend().frame(3).w, 290);
}

#[test]
fn mouse_resize_moves_the_border() {
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    settle(&mut m);
    // Drag window 1's right edge from 495 to 700.
    drag(&mut m, 1, Rect::new(0, 25, 700, 600));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 700, 600));
    assert_eq!(m.backend().frame(2), Rect::new(710, 25, 290, 600));
    // Drag window 2's left edge back to 400.
    drag(&mut m, 2, Rect::new(400, 25, 600, 600));
    assert_eq!(m.backend().frame(1).w, 390);
    assert_eq!(m.backend().frame(2), Rect::new(400, 25, 600, 600));
}

#[test]
fn mouse_resize_with_a_size_rounding_neighbour() {
    // Three windows: 1 on the left, 2 and 3 stacked on the right.
    let mut m = manager(0.42);
    for id in 1..=3 {
        m.backend.open(id, "a");
        m.refresh();
        settle(&mut m);
    }
    // Window 1 is a terminal that rounds its size to whole text rows,
    // so it never exactly matches its slot.
    m.backend.set_frame(1, Rect::new(0, 25, 495, 588));
    m.refresh();
    // The user drags the left edge of window 3 to x = 600.
    drag(&mut m, 3, Rect::new(600, 330, 400, 295));
    // The border between the columns follows the drag...
    assert_eq!(m.backend().frame(3).x, 600);
    assert_eq!(m.backend().frame(2).x, 600);
    assert_eq!(m.backend().frame(1).w, 590);
    // ...and the drag does not move the row border, which was not touched.
    assert_eq!(m.backend().frame(2).h, 295);
}

#[test]
fn mouse_resize_single_window_next_to_a_stack() {
    // Two windows stacked on the left (1 over 3), one on the right (2).
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    settle(&mut m);
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.open(3, "c");
    m.refresh();
    settle(&mut m);
    assert_eq!(m.backend().frame(3), Rect::new(0, 330, 495, 295));

    // Shrink the right window by dragging its left edge to x = 700...
    drag(&mut m, 2, Rect::new(700, 25, 300, 600));
    assert_eq!(m.backend().frame(2), Rect::new(700, 25, 300, 600));
    assert_eq!(m.backend().frame(1).w, 690);
    assert_eq!(m.backend().frame(3).w, 690);
    // ...then grow it back to x = 300.
    drag(&mut m, 2, Rect::new(300, 25, 700, 600));
    assert_eq!(m.backend().frame(2), Rect::new(300, 25, 700, 600));
    assert_eq!(m.backend().frame(1).w, 290);
    assert_eq!(m.backend().frame(3).w, 290);
    // The stacked windows keep their heights.
    assert_eq!(m.backend().frame(1).h, 295);
}

#[test]
fn mouse_move_snaps_back() {
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    settle(&mut m);
    drag(&mut m, 1, Rect::new(200, 200, 495, 600));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
}

/// Holds `button` with the modifier at `from`, drags through `path`,
/// then lets go.
fn gesture(
    m: &mut Manager<MockBackend>,
    button: MouseButton,
    from: (f32, f32),
    path: &[(f32, f32)],
) {
    m.backend.cursor = from;
    m.backend.gesture = Some(button);
    m.backend.mouse = button == MouseButton::Left;
    m.track_pointer();
    for &p in path {
        m.backend.cursor = p;
        m.track_pointer();
    }
    m.backend.gesture = None;
    m.backend.mouse = false;
    m.track_pointer();
}

/// One window on the left, two stacked on the right, with
/// `mouse_insert_modifier cmd`.
fn left_one_right_two() -> Manager<MockBackend> {
    let mut m = manager(0.0);
    let mut config = m.config().clone();
    config.mouse_insert_modifier = Some(Modifier::Cmd);
    m.set_config(config);
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(2);
    m.backend.open(3, "Notes");
    m.refresh();
    m.track_pointer();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
    m
}

#[test]
fn insert_drag_splits_the_window_it_is_dropped_on() {
    let mut m = left_one_right_two();
    m.backend.held = vec![Modifier::Cmd];
    // Grab the top right window, drop it on the bottom half of the left one.
    m.backend.cursor = (700.0, 150.0);
    m.backend.gesture = Some(MouseButton::Left);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.cursor = (200.0, 520.0);
    m.track_pointer();
    let overlay = m.backend().overlay.unwrap();
    assert_eq!(overlay.above, 1);
    assert_eq!(overlay.rect, Rect::new(0, 325, 495, 300), "the bottom half");
    m.backend.gesture = None;
    m.backend.mouse = false;
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 295));
    assert_eq!(m.backend().frame(2), Rect::new(0, 330, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 25, 495, 600));
}

#[test]
fn highlight_covers_a_window_that_did_not_fill_its_slot() {
    let mut m = left_one_right_two();
    // Like Terminal rounding its width to whole characters.
    let terminal = Rect::new(0, 25, 481, 593);
    m.backend.set_frame(1, terminal);
    m.refresh();
    assert_eq!(m.backend().frame(1), terminal);

    // Moved by its title bar.
    m.backend.cursor = (700.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(2, Rect::new(150, 300, 495, 295));
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay.unwrap().rect, terminal);
    // Off its right edge, in what is left of its slot: no target.
    m.backend.cursor = (488.0, 400.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    m.backend.mouse = false;
    m.track_pointer();
    settle(&mut m);
    // Laid out again, the app rounds its size again.
    m.backend.set_frame(1, terminal);
    m.refresh();

    // Moved with the modifier, swapping.
    m.backend.cursor = (700.0, 150.0);
    m.backend.gesture = Some(MouseButton::Left);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay.unwrap().rect, terminal);
    // And splitting it: the bottom half of where it really is.
    m.backend.held = vec![Modifier::Cmd];
    m.backend.cursor = (200.0, 520.0);
    m.track_pointer();
    assert_eq!(
        m.backend().overlay.unwrap().rect,
        Rect::new(0, 321, 481, 297)
    );
    m.backend.gesture = None;
    m.backend.mouse = false;
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
}

#[test]
fn highlight_follows_a_window_that_changes_under_it() {
    let mut m = left_one_right_two();
    m.backend.cursor = (700.0, 150.0);
    m.backend.gesture = Some(MouseButton::Left);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.cursor = (200.0, 400.0);
    m.track_pointer();
    assert_eq!(
        m.backend().overlay.unwrap().rect,
        Rect::new(0, 25, 495, 600)
    );
    let changes = m.backend().overlay_changes;
    // Holding still: nothing is redrawn.
    m.track_pointer();
    assert_eq!(m.backend().overlay_changes, changes);
    // The app settles a little narrower while the pointer rests on it.
    m.backend.set_frame(1, Rect::new(0, 25, 481, 593));
    m.refresh();
    m.track_pointer();
    assert_eq!(
        m.backend().overlay.unwrap().rect,
        Rect::new(0, 25, 481, 593)
    );
    m.backend.gesture = None;
    m.backend.mouse = false;
    m.track_pointer();
}

#[test]
fn warp_moves_a_window_into_its_neighbours_place() {
    let mut m = left_one_right_two();
    // The bottom right window goes left: the tall left window splits
    // into top and bottom, and the window takes the bottom, where it
    // came from. The top right one takes the whole right side.
    m.backend.focused = Some(3);
    m.execute(&Command::Warp(Direction::Left)).unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(0, 330, 495, 295));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
    // Nothing further left.
    assert!(m.execute(&Command::Warp(Direction::Left)).is_err());
    // And back.
    m.execute(&Command::Warp(Direction::Right)).unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
}

#[test]
fn warp_the_bottom_left_window_right() {
    // Two on the left, one on the right.
    let mut m = manager(0.0);
    open_many(&mut m, 1, 1, "Safari", (0, 0));
    open_many(&mut m, 2, 1, "Notes", (0, 0));
    m.backend.focused = Some(1);
    m.refresh();
    open_many(&mut m, 3, 1, "Terminal", (0, 0));
    assert_eq!(m.backend().frame(3), Rect::new(0, 330, 495, 295));
    m.backend.focused = Some(3);
    m.execute(&Command::Warp(Direction::Right)).unwrap();
    // The right window splits top and bottom; nothing side by side.
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
}

#[test]
fn balance_undoes_resizes_both_ways() {
    let mut m = left_one_right_two();
    let fresh: Vec<Rect> = (1..=3).map(|id| m.backend().frame(id)).collect();
    // The bottom right window made wider and taller.
    m.backend.focused = Some(3);
    m.execute(&Command::Resize(Direction::Left, Some(0.2)))
        .unwrap();
    m.execute(&Command::Resize(Direction::Up, Some(0.2)))
        .unwrap();
    assert_ne!(m.backend().frame(3), fresh[2]);
    m.execute(&Command::Balance).unwrap();
    let now: Vec<Rect> = (1..=3).map(|id| m.backend().frame(id)).collect();
    assert_eq!(now, fresh);
    // `balance area` gives the left window a third instead.
    m.execute(&Command::BalanceArea).unwrap();
    assert_eq!(m.backend().frame(1).w, 330);
}

#[test]
fn moving_a_window_just_opened_does_not_float_it() {
    // Two on the left, one on the right; the last one just opened.
    let mut m = manager(0.0);
    open_many(&mut m, 1, 1, "Safari", (0, 0));
    open_many(&mut m, 2, 1, "Notes", (0, 0));
    m.backend.focused = Some(1);
    m.refresh();
    open_many(&mut m, 3, 1, "Terminal", (0, 0));
    assert_eq!(m.tree().len(), 3);
    // Swapped, warped and resized right away: all stay tiled.
    m.backend.focused = Some(3);
    m.execute(&Command::Swap(Direction::Right)).unwrap();
    m.refresh();
    m.execute(&Command::Warp(Direction::Left)).unwrap();
    m.refresh();
    m.execute(&Command::Resize(Direction::Right, Some(0.1)))
        .unwrap();
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().len(), 3, "{:?}", m.tree().windows());
    assert_tidy(&m);
}

#[test]
fn warp_down_onto_the_window_below() {
    let mut m = left_one_right_two();
    m.backend.focused = Some(2);
    m.execute(&Command::Warp(Direction::Down)).unwrap();
    assert_eq!(m.backend().frame(3), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(2), Rect::new(505, 330, 495, 295));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
}

#[test]
fn insert_drag_onto_the_top_half_goes_above() {
    let mut m = left_one_right_two();
    m.backend.held = vec![Modifier::Cmd];
    gesture(&mut m, MouseButton::Left, (700.0, 150.0), &[(200.0, 100.0)]);
    assert_eq!(m.backend().frame(2), Rect::new(0, 25, 495, 295));
    assert_eq!(m.backend().frame(1), Rect::new(0, 330, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 25, 495, 600));
}

#[test]
fn insert_drag_onto_a_side_goes_beside() {
    let mut m = left_one_right_two();
    m.backend.held = vec![Modifier::Cmd];
    // The bottom right window onto the left edge of the left one.
    gesture(&mut m, MouseButton::Left, (700.0, 500.0), &[(30.0, 325.0)]);
    assert_eq!(m.tree().windows(), vec![3, 1, 2]);
    assert_eq!(m.backend().frame(3).x, 0);
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn drag_without_the_insert_modifier_still_swaps() {
    let mut m = left_one_right_two();
    gesture(&mut m, MouseButton::Left, (700.0, 150.0), &[(200.0, 520.0)]);
    assert_eq!(m.backend().frame(2), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(1), Rect::new(505, 25, 495, 295));
}

#[test]
fn modifier_drag_moves_a_tiled_window_from_anywhere_and_swaps() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.track_pointer();
    assert_eq!(m.backend().modifier, Some(Modifier::Alt));

    m.backend.cursor = (100.0, 300.0); // the middle of the window
    m.backend.gesture = Some(MouseButton::Left);
    m.backend.mouse = true;
    m.track_pointer();
    assert_eq!(m.backend().focus_calls.last(), Some(&1));
    m.backend.cursor = (150.0, 320.0);
    m.track_pointer();
    assert_eq!(
        m.backend().frame(1),
        Rect::new(50, 45, 495, 600),
        "follows the pointer"
    );
    assert_eq!(m.backend().overlay, None, "over its own slot");
    m.backend.cursor = (700.0, 300.0);
    m.track_pointer();
    assert_eq!(m.backend().frame(1).x, 600);
    assert_eq!(m.backend().overlay.map(|o| o.above), Some(2));
    // A poll in the middle must not pull the window back.
    m.refresh();
    assert_eq!(m.backend().frame(1).x, 600);

    m.backend.gesture = None;
    m.backend.mouse = false;
    m.track_pointer();
    assert_eq!(m.tree().windows(), vec![2, 1]);
    assert_eq!(m.backend().overlay, None);
    assert_eq!(m.backend().frame(1), Rect::new(505, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(0, 25, 495, 600));
}

#[test]
fn modifier_drag_dropped_nowhere_returns_the_window() {
    let mut m = manager(0.42);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    settle(&mut m);
    gesture(&mut m, MouseButton::Left, (100.0, 300.0), &[(130.0, 330.0)]);
    assert!(m.is_animating(), "slides back");
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
}

#[test]
fn modifier_right_drag_resizes_from_the_nearest_edge() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    // Grabbed in its right half: the right edge follows.
    gesture(
        &mut m,
        MouseButton::Right,
        (400.0, 500.0),
        &[(450.0, 500.0), (500.0, 500.0)],
    );
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 595, 600));
    assert_eq!(m.backend().frame(2), Rect::new(605, 25, 395, 600));
    // Window 2 grabbed in its left half moves the same border back.
    gesture(
        &mut m,
        MouseButton::Right,
        (650.0, 300.0),
        &[(550.0, 300.0)],
    );
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
    assert_eq!(
        m.backend().overlay_changes,
        0,
        "a resize shows no highlight"
    );
}

#[test]
fn modifier_resize_follows_the_pointer_without_lag() {
    let mut m = manager(0.42);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    settle(&mut m);
    m.backend.cursor = (400.0, 500.0);
    m.backend.gesture = Some(MouseButton::Right);
    m.track_pointer();
    m.backend.cursor = (500.0, 500.0);
    m.track_pointer();
    assert!(!m.is_animating(), "no easing while the border is held");
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 595, 600));
    assert_eq!(m.backend().frame(2), Rect::new(605, 25, 395, 600));
    m.backend.gesture = None;
    m.track_pointer();
}

#[test]
fn modifier_drags_move_and_resize_floating_windows_freely() {
    let mut m = manager(0.0);
    m.backend.open(2, "Calculator"); // floats; in front of the terminal
    m.backend.open(1, "Terminal");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    gesture(&mut m, MouseButton::Left, (150.0, 150.0), &[(250.0, 200.0)]);
    assert_eq!(m.backend().frame(2), Rect::new(200, 150, 300, 200));
    assert_eq!(
        m.backend().frame(1),
        Rect::new(0, 25, 1000, 600),
        "untouched"
    );
    assert_eq!(m.backend().overlay_changes, 0);
    m.refresh();
    gesture(
        &mut m,
        MouseButton::Right,
        (490.0, 340.0),
        &[(540.0, 370.0)],
    );
    assert_eq!(m.backend().frame(2), Rect::new(200, 150, 350, 230));
    // Grabbed top-left, and never smaller than the minimum.
    m.refresh();
    gesture(
        &mut m,
        MouseButton::Right,
        (210.0, 160.0),
        &[(900.0, 900.0)],
    );
    assert_eq!(m.backend().frame(2), Rect::new(500, 330, 50, 50));
}

#[test]
fn modifier_click_on_a_window_still_animating_does_not_swap() {
    let mut m = manager(0.42);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    settle(&mut m);
    m.execute(&Command::Balance).unwrap();
    m.backend.focused = Some(1);
    m.refresh();
    m.execute(&Command::Swap(Direction::Right)).unwrap();
    m.tick(1.0 / 60.0);
    // Window 1 is on its way right; the pointer is over the slot it
    // left, which is window 2's now.
    let f = m.backend().frame(1);
    let at = (f.x as f32 + 10.0, 300.0);
    gesture(&mut m, MouseButton::Left, at, &[(at.0 + 2.0, 301.0)]);
    assert_eq!(m.tree().windows(), vec![2, 1], "no second swap");
    settle(&mut m);
    assert_eq!(m.backend().frame(1), Rect::new(505, 25, 495, 600));
}

#[test]
fn modifier_click_focuses_without_moving() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    gesture(&mut m, MouseButton::Left, (700.0, 300.0), &[]);
    assert_eq!(m.backend().focus_calls.last(), Some(&2));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn gesture_wins_over_a_click_seen_a_frame_earlier() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.track_pointer();
    // The button state arrives a frame before the gesture does.
    m.backend.cursor = (100.0, 300.0);
    m.backend.mouse = true;
    m.track_pointer();
    gesture(&mut m, MouseButton::Left, (100.0, 300.0), &[(700.0, 300.0)]);
    assert_eq!(m.tree().windows(), vec![2, 1]);
}

#[test]
fn mouse_modifier_off_disables_gestures() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.execute(&Command::parse("config mouse_modifier off").unwrap())
        .unwrap();
    m.track_pointer();
    assert_eq!(m.backend().modifier, None);
    gesture(&mut m, MouseButton::Left, (100.0, 300.0), &[(700.0, 300.0)]);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
}

#[test]
fn closing_the_grabbed_window_ends_the_gesture() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.cursor = (100.0, 300.0);
    m.backend.gesture = Some(MouseButton::Left);
    m.track_pointer();
    m.backend.cursor = (700.0, 300.0);
    m.track_pointer();
    assert!(m.backend().overlay.is_some());
    m.backend.close(1);
    m.refresh();
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    assert_eq!(m.tree().windows(), vec![2]);
    m.backend.gesture = None;
    m.track_pointer();
    assert_eq!(m.backend().frame(2), Rect::new(0, 25, 1000, 600));
}

fn ffm() -> Manager<MockBackend> {
    let mut m = manager(0.0);
    m.config.focus_follows_mouse = true;
    m
}

/// Moves the pointer to `to` and lets it rest there for `secs`.
fn hover(m: &mut Manager<MockBackend>, to: (f32, f32), secs: f64) {
    m.backend.cursor = to;
    m.track_pointer();
    let mut t = 0.0;
    while t < secs {
        m.tick(0.02);
        m.track_pointer();
        t += 0.02;
    }
}

#[test]
fn mouse_follows_focus_warps_to_the_focused_window() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.cursor = (100.0, 300.0);
    m.execute(&Command::Focus(Direction::Right)).unwrap();
    assert!(m.backend().warps.is_empty(), "off by default");

    m.execute(&Command::parse("config mouse_follows_focus on").unwrap())
        .unwrap();
    m.backend.cursor = (700.0, 300.0);
    m.execute(&Command::Focus(Direction::Left)).unwrap();
    assert_eq!(m.backend().warps, vec![(247.5, 325.0)]);
    // Swapping takes the pointer along with the window.
    m.execute(&Command::Swap(Direction::Right)).unwrap();
    assert_eq!(m.backend().warps.last(), Some(&(752.5, 325.0)));
    // Already on the window: the pointer stays put.
    m.backend.cursor = (100.0, 100.0);
    m.execute(&Command::Focus(Direction::Left)).unwrap();
    assert_eq!(m.backend().warps.len(), 2);
}

#[test]
fn focus_follows_mouse_after_a_short_rest() {
    let mut m = ffm();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.2);
    assert!(m.backend().focus_calls.is_empty(), "already focused");
    hover(&mut m, (700.0, 300.0), 0.05);
    assert!(m.backend().focus_calls.is_empty(), "only passing by");
    hover(&mut m, (710.0, 300.0), 0.1);
    assert_eq!(m.backend().focus_calls, vec![2]);
    hover(&mut m, (720.0, 310.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2], "once per visit");
}

#[test]
fn focus_follows_mouse_ignores_windows_moving_under_a_still_pointer() {
    let mut m = ffm();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    hover(&mut m, (700.0, 300.0), 0.2);
    m.backend.focus_calls.clear();
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::Swap(Direction::Left)).unwrap();
    m.refresh();
    hover(&mut m, (700.0, 300.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
}

#[test]
fn focus_follows_mouse_keeps_floating_windows_and_menus_visible() {
    let mut m = ffm();
    m.backend.open(3, "Calculator"); // floating, in front
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(3);
    m.refresh();
    // Window 1 lies partly under the calculator: raising it would hide it.
    hover(&mut m, (450.0, 500.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    // A menu open over window 2.
    m.backend.menu = Some(Rect::new(600, 200, 200, 300));
    hover(&mut m, (700.0, 300.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    m.backend.menu = None;
    hover(&mut m, (650.0, 550.0), 0.3);
    assert!(m.backend().focus_calls.is_empty(), "same visit");
    hover(&mut m, (100.0, 150.0), 0.3); // the calculator
    hover(&mut m, (700.0, 300.0), 0.3);
    assert_eq!(m.backend().focus_calls.last(), Some(&2));
}

#[test]
fn focus_follows_mouse_goes_over_a_floating_window_for_a_pointer_that_stays() {
    let mut m = ffm();
    m.backend.open(3, "Calculator"); // floating, in front
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(3);
    m.refresh();
    // Passing over window 1 on the way to the calculator: it stays in front.
    hover(&mut m, (450.0, 500.0), 0.3);
    hover(&mut m, (100.0, 150.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    // Resting on window 1: the user wants it, calculator or not.
    hover(&mut m, (450.0, 500.0), 0.5);
    assert_eq!(m.backend().focus_calls, vec![1]);
}

#[test]
fn focus_follows_mouse_looks_through_helper_windows() {
    let mut m = ffm();
    // An invisible window some tool keeps over everything.
    m.backend.windows.push(WindowInfo {
        id: 50,
        frame: Rect::new(0, 0, 1000, 700),
        app: "borders".into(),
        tileable: false,
        movable: false,
    });
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    hover(&mut m, (100.0, 300.0), 0.1);
    hover(&mut m, (700.0, 300.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2]);
}

#[test]
fn focus_follows_mouse_waits_out_mission_control() {
    let mut m = ffm();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.1);
    m.backend.overview = true;
    hover(&mut m, (700.0, 300.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    m.backend.overview = false;
    hover(&mut m, (100.0, 300.0), 0.3);
    hover(&mut m, (700.0, 300.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2]);
}

#[test]
fn focus_follows_mouse_leaves_spotlight_open() {
    let mut m = ffm();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.1);
    m.backend.panel = true;
    hover(&mut m, (700.0, 300.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    // Closed: the next window the pointer goes to gets focus again.
    m.backend.panel = false;
    hover(&mut m, (100.0, 300.0), 0.3);
    hover(&mut m, (700.0, 300.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2]);
}

#[test]
fn focus_follows_mouse_waits_while_a_button_is_down() {
    let mut m = ffm();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.1);
    m.backend.mouse = true;
    hover(&mut m, (700.0, 300.0), 0.3);
    assert!(m.backend().focus_calls.is_empty());
    m.backend.mouse = false;
}

/// The main display (Space 10) and one to its right (Space 20).
fn two_displays() -> Manager<MockBackend> {
    let mut m = manager(0.0);
    m.backend.active = 10;
    m.backend.displays = vec![
        Display {
            frame: Rect::new(0, 0, 1000, 625),
            area: Rect::new(0, 25, 1000, 600),
            space: 10,
        },
        Display {
            frame: Rect::new(1000, 0, 800, 625),
            area: Rect::new(1000, 25, 800, 600),
            space: 20,
        },
    ];
    m
}

/// Opens window `id` on the display showing `space`, focused.
fn open_on(m: &mut Manager<MockBackend>, id: WinId, space: u64) {
    m.backend.open(id, "App");
    m.backend.space_of.insert(id, space);
    let x = if space == 20 { 1100 } else { 100 };
    m.backend.windows.last_mut().unwrap().frame = Rect::new(x, 100, 300, 200);
    m.refresh();
}

const MAIN: Rect = Rect::new(0, 25, 1000, 600);
const SECOND: Rect = Rect::new(1000, 25, 800, 600);

#[test]
fn each_display_tiles_its_own_windows() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
    assert_eq!(m.backend().frame(3), SECOND);
    // A new window splits the window focused on its own display.
    open_on(&mut m, 4, 20);
    assert_eq!(m.backend().frame(3), Rect::new(1000, 25, 395, 600));
    assert_eq!(m.backend().frame(4), Rect::new(1405, 25, 395, 600));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn commands_act_on_the_display_of_the_focused_window() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    open_on(&mut m, 4, 20);
    m.backend.focused = Some(3);
    m.refresh();
    assert_eq!(m.active_space(), 20);
    m.execute(&Command::Rotate).unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(3), Rect::new(1000, 25, 800, 295));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    m.backend.focused = Some(1);
    m.refresh();
    assert_eq!(m.active_space(), 10);
}

#[test]
fn focus_crosses_to_the_next_display_at_the_edge() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::Focus(Direction::Right)).unwrap();
    assert_eq!(m.backend().focused, Some(3));
    assert_eq!(m.active_space(), 20);
    m.execute(&Command::Focus(Direction::Left)).unwrap();
    assert_eq!(m.backend().focused, Some(2));
    assert_eq!(m.active_space(), 10);
    assert!(m.execute(&Command::Focus(Direction::Left)).is_ok());
    assert_eq!(m.backend().focused, Some(1));
    assert!(m.execute(&Command::Focus(Direction::Left)).is_err());
}

#[test]
fn warp_takes_a_window_to_an_empty_display() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::Warp(Direction::Right)).unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(2), SECOND);
    assert_eq!(m.backend().frame(1), MAIN);
    // macOS has not said it moved yet: the layout still holds it.
    m.refresh();
    assert_eq!(m.backend().frame(2), SECOND);
    // And back, next to the window there.
    m.backend.space_of.insert(2, 20);
    m.execute(&Command::Warp(Direction::Left)).unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn swap_trades_windows_across_displays() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::Swap(Direction::Right)).unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(2), SECOND);
    assert_eq!(m.backend().frame(3), Rect::new(505, 25, 495, 600));
    assert_eq!(m.active_space(), 20);
}

#[test]
fn a_window_the_user_puts_on_another_display_joins_its_layout() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    // Moved there some other way than cberry (the Window menu, say).
    m.backend.space_of.insert(1, 20);
    m.backend
        .windows
        .iter_mut()
        .find(|w| w.id == 1)
        .unwrap()
        .frame = Rect::new(1200, 300, 300, 200);
    m.refresh();
    assert_eq!(m.backend().frame(2), MAIN);
    assert_eq!(m.backend().frame(3).w + m.backend().frame(1).w, 790);
}

#[test]
fn dragging_a_window_to_another_display_moves_it_there() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    // Window 2 by its title bar, over the left of window 3: it splits
    // window 3 (only a highlight of that half shows), leaving window 1
    // alone on the main display.
    m.backend.cursor = (700.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(2, Rect::new(1050, 200, 495, 600));
    m.backend.cursor = (1100.0, 330.0);
    m.track_pointer();
    let overlay = m.backend().overlay.unwrap();
    assert_eq!(overlay.above, 3);
    assert_eq!(overlay.rect, SECOND.half(Direction::Left));
    m.backend.mouse = false;
    m.track_pointer();
    m.refresh();
    assert_eq!(m.backend().frame(2), Rect::new(1000, 25, 395, 600));
    assert_eq!(m.backend().frame(3), Rect::new(1405, 25, 395, 600));
    assert_eq!(m.backend().frame(1), MAIN);

    // Window 1 onto a third display, empty: it moves there.
    m.backend.displays.push(Display {
        frame: Rect::new(-800, 0, 800, 625),
        area: Rect::new(-800, 25, 800, 600),
        space: 30,
    });
    m.refresh();
    m.backend.cursor = (200.0, 35.0);
    m.backend.mouse = true;
    m.track_pointer();
    m.backend.set_frame(1, Rect::new(-600, 200, 1000, 600));
    m.backend.cursor = (-400.0, 300.0);
    m.track_pointer();
    assert_eq!(m.backend().overlay, None);
    m.backend.mouse = false;
    m.track_pointer();
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(-800, 25, 800, 600));
    assert_eq!(m.backend().frame(2), Rect::new(1000, 25, 395, 600));
}

#[test]
fn send_display_moves_the_window_straight_there() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 10);
    open_on(&mut m, 3, 20);
    open_on(&mut m, 4, 20);
    // From the far right of the second display to the first.
    m.backend.focused = Some(4);
    m.refresh();
    m.execute(&Command::parse("send-display prev").unwrap())
        .unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(3), SECOND);
    // It splits the window last focused there, tall: one above the other.
    assert_eq!(m.backend().frame(4), Rect::new(505, 330, 495, 295));
    assert_eq!(m.active_space(), 10);
    m.execute(&Command::parse("send-display 2").unwrap())
        .unwrap();
    m.refresh();
    assert_eq!(m.backend().frame(4).w, 395);
    assert!(
        m.execute(&Command::parse("send-display 2").unwrap())
            .is_err()
    );
    assert!(
        m.execute(&Command::parse("send-display 3").unwrap())
            .is_err()
    );
}

#[test]
fn spaces_are_numbered_on_the_display_of_the_focused_window() {
    let mut m = two_displays();
    m.backend.display_spaces = vec![vec![10, 11], vec![20, 21, 22]];
    m.execute(&Command::parse("label 1 mail").unwrap()).unwrap();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 20);
    m.backend.focused = Some(2);
    m.refresh();
    let list = m.execute(&Command::Label(None)).unwrap();
    assert_eq!(list, "1\tmail\tcurrent\n2\t-\n3\t-\n");
    // Switches the second display, not the main one.
    m.execute(&Command::parse("space 3").unwrap()).unwrap();
    assert_eq!(m.backend().displays[1].space, 22);
    assert_eq!(m.backend().displays[0].space, 10);
    assert!(m.execute(&Command::parse("space 4").unwrap()).is_err());
    // And sends there too.
    m.backend.displays[1].space = 20;
    m.refresh();
    m.execute(&Command::parse("send 2").unwrap()).unwrap();
    assert_eq!(m.backend().space_of[&2], 21);
}

#[test]
fn windows_already_tiled_stay_where_they_are() {
    let mut first = manager(0.0);
    first.backend.open(1, "A");
    first.backend.open(2, "B");
    first.backend.open(3, "C");
    first.refresh();
    // Laid out one way, then cberry starts anew, seeing them in another
    // order.
    first.execute(&Command::parse("focus left").unwrap()).ok();
    let mut windows = first.backend().windows.clone();
    let before: Vec<_> = windows.iter().map(|w| (w.id, w.frame)).collect();
    windows.reverse();
    let mut m = manager(0.0);
    m.backend.windows = windows;
    m.backend.space_of = first.backend().space_of.clone();
    m.backend.focused = Some(1);
    m.refresh();
    for (id, frame) in before {
        assert_eq!(m.backend().frame(id), frame);
    }
}

#[test]
fn the_border_catches_up_with_a_frame_seen_mid_slide() {
    let mut m = manager(0.0);
    m.config.border = true;
    m.backend.open(1, "A");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    m.pump();
    let real = m.backend().frame(1);
    // Seen while its Space slid in.
    m.frames
        .insert(1, Rect::new(real.x + 400, real.y, real.w, real.h));
    m.frame_checked = None;
    m.pump();
    assert_eq!(m.frames[&1], real);
    assert_eq!(m.shown_border.map(|b| b.rect), Some(real));
}

#[test]
fn going_after_a_sent_window_focuses_it() {
    let mut m = two_displays();
    m.backend.display_spaces = vec![vec![10, 11], vec![20, 21, 22]];
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 20);
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::parse("send 2").unwrap()).unwrap();
    m.backend.focused = None;
    m.backend.focus_calls.clear();
    m.execute(&Command::parse("space 2").unwrap()).unwrap();
    assert_eq!(m.backend().focus_calls, [2]);
    // macOS hands focus elsewhere: it is taken back.
    m.backend.focused = Some(1);
    m.backend.focus_calls.clear();
    std::thread::sleep(HOLD_FOCUS_RETRY);
    m.pump();
    assert_eq!(m.backend().focus_calls, [2]);
    // Only for a moment, and only that once.
    m.holding_focus = None;
    m.backend.focus_calls.clear();
    m.execute(&Command::parse("space 2").unwrap()).unwrap();
    assert!(m.backend().focus_calls.is_empty());
}

#[test]
fn unplugging_a_display_brings_its_windows_to_the_one_left() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 20);
    m.backend.displays.truncate(1);
    // macOS moves the windows over, to the Space shown there.
    m.backend.space_of.insert(2, 10);
    m.backend
        .windows
        .iter_mut()
        .find(|w| w.id == 2)
        .unwrap()
        .frame = Rect::new(400, 100, 300, 200);
    m.refresh();
    assert_eq!(m.backend().frame(1).w, 495);
    assert_eq!(m.backend().frame(2).w, 495);
}

fn three_spaces() -> Manager<MockBackend> {
    let mut m = manager(0.0);
    m.backend.spaces = vec![10, 20, 30];
    m.backend.active = 10;
    for line in [
        "label 1 general",
        "label 2 web",
        "label 3 coding",
        "rule space web Safari",
    ] {
        m.execute(&Command::parse(line).unwrap()).unwrap();
    }
    m
}

/// 1 on the left, 2 over 3 on the right, on the active Space.
fn three_tiled(m: &mut Manager<MockBackend>) {
    for (id, app) in [(1, "Terminal"), (2, "Notes"), (3, "Mail")] {
        m.backend.open(id, app);
        m.backend.focused = Some(id);
        m.refresh();
    }
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
}

#[test]
fn a_floated_window_tiles_where_a_rotation_would_have_put_it() {
    let mut m = three_spaces();
    three_tiled(&mut m);
    let mut turned = m.tree().clone();
    turned.rotate();
    m.execute(&Command::ToggleFloat).unwrap();
    m.backend.focused = Some(1);
    m.refresh();
    m.execute(&Command::Rotate).unwrap();
    m.backend.focused = Some(3);
    m.execute(&Command::ToggleFloat).unwrap();
    // 1 on top, 3 beside 2 below it, 3 on the left.
    assert_eq!(m.tree(), &turned);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 295));
    assert_eq!(m.backend().frame(3), Rect::new(0, 330, 495, 295));
    assert_eq!(m.backend().frame(2), Rect::new(505, 330, 495, 295));
}

#[test]
fn a_floated_window_tiles_where_it_was() {
    let mut m = three_spaces();
    three_tiled(&mut m);
    let before = m.tree().clone();
    m.execute(&Command::ToggleFloat).unwrap();
    // The focus moves on to 1 while 3 floats.
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.focused = Some(3);
    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree(), &before, "under 2, not beside 1");
    assert!(m.spots.is_empty(), "forgotten once back");
}

#[test]
fn a_window_sent_between_two_side_by_side_spaces_stays_in_two_columns() {
    let mut m = three_spaces();
    m.backend.active = 30;
    m.backend.open(4, "Zed");
    m.refresh();
    m.backend.open(5, "Finder");
    m.refresh();
    m.backend.active = 10;
    m.refresh();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Notes");
    m.backend.focused = Some(2);
    m.refresh();
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
    m.execute(&Command::parse("send coding").unwrap()).unwrap();
    m.backend.active = 30;
    m.refresh();
    // Under 5, on the right: no third column.
    assert_eq!(m.backend().frame(4), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(5), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(2), Rect::new(505, 330, 495, 295));
}

#[test]
fn a_window_sent_to_another_space_takes_the_same_place_there() {
    let mut m = three_spaces();
    m.backend.active = 30;
    m.backend.open(4, "Zed");
    m.refresh();
    m.backend.open(5, "Finder");
    m.refresh();
    m.backend.active = 10;
    m.refresh();
    three_tiled(&mut m);
    m.execute(&Command::parse("send coding").unwrap()).unwrap();
    assert!(m.spots.is_empty());
    m.backend.active = 30;
    m.refresh();
    // 4 on the left, 5 over 3 on the right, as 3 was on Space 1.
    assert_eq!(m.backend().frame(4), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(5), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
    // And back again: under 2, where it started.
    m.backend.focused = Some(3);
    m.execute(&Command::parse("send general").unwrap()).unwrap();
    m.backend.active = 10;
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 295));
    assert_eq!(m.backend().frame(3), Rect::new(505, 330, 495, 295));
}

#[test]
fn space_rule_sends_new_windows_to_their_space() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.refresh();
    assert_eq!(m.backend().space_of[&2], 20);
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    // Over there it is tiled like any other window.
    m.backend.active = 20;
    m.refresh();
    assert_eq!(m.tree().windows(), vec![2]);
    // A window opened on its own Space stays.
    m.backend.open(3, "Safari");
    m.refresh();
    assert_eq!(m.backend().space_of[&3], 20);
    assert_eq!(m.tree().windows(), vec![2, 3]);
}

#[test]
fn space_rule_can_take_you_with_the_window() {
    let mut m = three_spaces();
    m.execute(&Command::parse("rule space web Safari --follow").unwrap())
        .unwrap();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.refresh();
    assert_eq!(m.backend().space_of[&2], 20);
    assert_eq!(m.backend().active, 20);
    assert_eq!(m.backend().focused, Some(2));
    m.refresh();
    assert_eq!(m.tree().windows(), vec![2]);
}

fn with_scratchpad() -> Manager<MockBackend> {
    let mut m = three_spaces();
    run(&mut m, "scratchpad term kitty 4:4:0:0:2:2").unwrap();
    m.backend.open(1, "Safari2");
    m.refresh();
    m
}

#[test]
fn a_scratchpad_starts_its_app_and_floats_in_focus() {
    let mut m = with_scratchpad();
    run(&mut m, "scratchpad toggle term").unwrap();
    assert_eq!(m.backend().launched, ["kitty"]);
    m.backend.open(2, "kitty");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().focused, Some(2));
    let cell = m.inner_area().grid_cell([4, 4, 0, 0, 2, 2]);
    assert_eq!(m.backend().frame(2), cell);
}

#[test]
fn a_scratchpad_goes_away_and_comes_here() {
    let mut m = with_scratchpad();
    run(&mut m, "scratchpad toggle term").unwrap();
    m.backend.open(2, "kitty");
    m.refresh();
    run(&mut m, "scratchpad toggle term").unwrap();
    assert_eq!(m.backend().hidden.last(), Some(&(2, true)));
    assert_eq!(m.backend().focused, Some(1));
    // On another Space, it comes along.
    m.backend.active = 30;
    m.refresh();
    run(&mut m, "scratchpad toggle term").unwrap();
    assert_eq!(m.backend().space_of[&2], 30);
    assert_eq!(m.backend().hidden.last(), Some(&(2, false)));
    assert_eq!(m.backend().focused, Some(2));
}

#[test]
fn a_scratchpad_closes_when_the_space_changes() {
    let mut m = with_scratchpad();
    run(&mut m, "scratchpad toggle term").unwrap();
    m.backend.open(2, "kitty");
    m.refresh();
    m.backend.hidden.clear();
    m.refresh();
    assert!(m.backend().hidden.is_empty());
    m.backend.active = 20;
    m.backend.focused = None;
    m.refresh();
    m.pump();
    assert_eq!(m.backend().hidden, [(2, true)]);
    m.refresh();
    m.pump();
    assert_eq!(m.backend().hidden.len(), 1);
    // It comes back with the key.
    run(&mut m, "scratchpad toggle term").unwrap();
    assert_eq!(m.backend().space_of[&2], 20);
    assert_eq!(m.backend().focused, Some(2));
}

#[test]
fn a_scratchpad_left_at_once_does_not_come_back() {
    let mut m = with_scratchpad();
    run(&mut m, "scratchpad toggle term").unwrap();
    m.backend.open(2, "kitty");
    m.refresh();
    assert!(m.holding_focus.is_some());
    m.backend.active = 20;
    m.backend.focused = None;
    m.refresh();
    m.backend.focus_calls.clear();
    std::thread::sleep(HOLD_FOCUS_RETRY);
    m.pump();
    assert!(m.backend().focus_calls.is_empty());
}

#[test]
fn leaving_a_scratchpad_focuses_a_window_of_the_new_space_first() {
    let mut m = with_scratchpad();
    m.backend.active = 20;
    m.backend.open(3, "Mail");
    m.refresh();
    m.backend.active = 10;
    m.refresh();
    run(&mut m, "scratchpad toggle term").unwrap();
    m.backend.open(2, "kitty");
    m.refresh();
    m.backend.focus_calls.clear();
    m.backend.hidden.clear();
    m.backend.active = 20;
    m.backend.focused = Some(2);
    m.refresh();
    assert_eq!(m.backend().focus_calls.first(), Some(&3));
    // Only once focus has gone there.
    assert!(m.backend().hidden.is_empty());
    m.pump();
    assert_eq!(m.backend().hidden, [(2, true)]);
}

#[test]
fn a_scratchpad_out_by_other_means_closes_too() {
    let mut m = with_scratchpad();
    // Clicked in the Dock, not called with the key.
    m.backend.open(2, "kitty");
    m.refresh();
    m.backend.active = 20;
    m.backend.focused = None;
    m.refresh();
    m.pump();
    assert_eq!(m.backend().hidden, [(2, true)]);
}

#[test]
fn a_scratchpads_windows_are_not_tiled() {
    let mut m = with_scratchpad();
    m.backend.open(2, "kitty");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    assert!(run(&mut m, "scratchpad toggle nothing").is_err());
}

#[test]
fn grid_rule_floats_new_windows_at_their_cell() {
    let mut m = manager(0.0);
    m.execute(&Command::GridRule {
        grid: [2, 2, 1, 0, 1, 1],
        app: "Notes".into(),
    })
    .unwrap();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Notes");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(2), Rect::new(500, 25, 500, 300));
    // It stays a floating window: later polls leave it be.
    m.backend.set_frame(2, Rect::new(10, 40, 400, 300));
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(2), Rect::new(10, 40, 400, 300));
    // And can be tiled by hand.
    m.backend.focused = Some(2);
    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree().windows(), vec![1, 2]);
}

#[test]
fn grid_command_floats_the_focused_window_at_a_cell() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    m.backend.focused = Some(2);
    m.execute(&Command::Grid([2, 2, 1, 0, 1, 1])).unwrap();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(2), Rect::new(500, 25, 500, 300));
    // It stays floating: later polls leave it be.
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(2), Rect::new(500, 25, 500, 300));
    // Already floating: it just moves to another cell.
    m.execute(&Command::Grid([2, 2, 0, 1, 1, 1])).unwrap();
    assert_eq!(m.backend().frame(2), Rect::new(0, 325, 500, 300));
    // And `cberry float` tiles it again.
    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree().windows(), vec![1, 2]);
}

#[test]
fn grid_command_needs_a_focused_window() {
    let mut m = manager(0.0);
    assert!(m.execute(&Command::Grid([2, 2, 0, 0, 1, 1])).is_err());
}

#[test]
fn grid_command_stays_on_a_floating_windows_display() {
    let mut m = two_displays();
    open_on(&mut m, 1, 10);
    open_on(&mut m, 2, 20);
    m.backend.focused = Some(2);
    m.refresh();
    m.execute(&Command::ToggleFloat).unwrap();
    m.backend.focused = Some(1);
    m.refresh();
    assert_eq!(m.active_space(), 10);
    // Focus on a floating window does not make its display current.
    m.backend.focused = Some(2);
    m.refresh();
    assert_eq!(m.active_space(), 10);
    m.execute(&Command::Grid([2, 2, 0, 0, 1, 1])).unwrap();
    assert_eq!(m.backend().frame(2), Rect::new(1000, 25, 400, 300));
}

#[test]
fn resize_grows_and_shrinks_a_floating_window_by_axis() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.backend.open(3, "Mail");
    m.refresh();
    m.backend.focused = Some(3);
    m.execute(&Command::Grid([4, 4, 1, 1, 2, 2])).unwrap();
    let tiled = m.backend().frame(1);
    let start = Rect::new(250, 175, 500, 300);
    assert_eq!(m.backend().frame(3), start);
    m.backend.focused = Some(3);
    let resize = |m: &mut Manager<MockBackend>, dir| {
        m.execute(&Command::Resize(dir, Some(0.1))).unwrap();
    };
    // The top-left corner stays: right and down grow, left and up shrink.
    resize(&mut m, Direction::Right);
    assert_eq!(m.backend().frame(3), Rect::new(250, 175, 600, 300));
    resize(&mut m, Direction::Left);
    assert_eq!(m.backend().frame(3), start);
    resize(&mut m, Direction::Left);
    assert_eq!(m.backend().frame(3), Rect::new(250, 175, 400, 300));
    resize(&mut m, Direction::Down);
    assert_eq!(m.backend().frame(3), Rect::new(250, 175, 400, 360));
    resize(&mut m, Direction::Up);
    resize(&mut m, Direction::Up);
    assert_eq!(m.backend().frame(3), Rect::new(250, 175, 400, 240));
    // The tiled windows were not the ones meant.
    assert_eq!(m.backend().frame(1), tiled);
}

#[test]
fn resize_keeps_a_floating_windows_top_left_corner_at_the_display_edge() {
    let mut m = manager(0.0);
    m.backend.open(1, "Notes");
    m.refresh();
    m.backend.focused = Some(1);
    m.execute(&Command::Grid([2, 2, 0, 0, 1, 1])).unwrap();
    m.execute(&Command::Resize(Direction::Right, Some(0.1)))
        .unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 600, 300));
    m.execute(&Command::Resize(Direction::Down, Some(0.1)))
        .unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 600, 360));
}

#[test]
fn resize_keeps_a_floating_window_within_its_display() {
    let mut m = manager(0.0);
    m.backend.open(1, "Notes");
    m.refresh();
    m.backend.focused = Some(1);
    m.execute(&Command::Grid([1, 1, 0, 0, 1, 1])).unwrap();
    // Already as wide and as tall as the display.
    assert!(
        m.execute(&Command::Resize(Direction::Right, Some(0.1)))
            .is_err()
    );
    assert!(
        m.execute(&Command::Resize(Direction::Down, Some(0.1)))
            .is_err()
    );
    // Never below the smallest size a gesture leaves.
    m.execute(&Command::Resize(Direction::Left, Some(0.99)))
        .unwrap();
    assert_eq!(m.backend().frame(1).w, MIN_GESTURE_SIZE);
    assert!(
        m.execute(&Command::Resize(Direction::Left, Some(0.1)))
            .is_err()
    );
}

#[test]
fn grid_and_floating_resize_animate() {
    let mut m = manager(0.42);
    m.backend.open(1, "Notes");
    m.backend.open(2, "Mail");
    m.refresh();
    settle(&mut m);
    m.backend.focused = Some(2);
    let start = m.backend().frame(2);
    let cell = Rect::new(250, 175, 500, 300);
    m.execute(&Command::Grid([4, 4, 1, 1, 2, 2])).unwrap();
    assert_eq!(m.backend().frame(2), start, "not there at once");
    m.tick(1.0 / 60.0);
    let between = m.backend().frame(2);
    assert_ne!(between, start);
    assert_ne!(between, cell);
    // A key pressed twice in flight adds up from where it is heading.
    m.execute(&Command::Resize(Direction::Right, Some(0.1)))
        .unwrap();
    m.execute(&Command::Resize(Direction::Right, Some(0.1)))
        .unwrap();
    settle(&mut m);
    assert_eq!(m.backend().frame(2), Rect::new(250, 175, 700, 300));
    // Polls leave it there.
    m.refresh();
    assert_eq!(m.backend().frame(2), Rect::new(250, 175, 700, 300));
}

#[test]
fn resize_leaves_a_fixed_size_floating_window_alone() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Calculator");
    m.backend.windows.last_mut().unwrap().tileable = false;
    m.refresh();
    let before = m.backend().frame(2);
    m.backend.focused = Some(2);
    assert!(
        m.execute(&Command::Resize(Direction::Right, Some(0.1)))
            .is_err()
    );
    assert_eq!(m.backend().frame(2), before);
}

#[test]
fn grid_rule_puts_fixed_size_windows_in_the_corner() {
    let mut m = manager(0.0);
    m.execute(&Command::GridRule {
        grid: [4, 4, 3, 3, 1, 1],
        app: "Hesap Makinesi".into(),
    })
    .unwrap();
    m.refresh();
    m.backend.windows.push(WindowInfo {
        id: 7,
        frame: Rect::new(100, 100, 230, 408),
        app: "Hesap Makinesi".into(),
        tileable: false,
        movable: true,
    });
    m.refresh();
    // Area 0,25 1000x600: right and bottom edges at 1000 and 625.
    assert_eq!(m.backend().frame(7), Rect::new(770, 217, 230, 408));
    assert!(m.tree().is_empty());
}

#[test]
fn grid_rule_leaves_windows_open_before_it_alone() {
    let mut m = manager(0.0);
    m.backend.open(1, "Notes");
    m.refresh();
    m.execute(&Command::GridRule {
        grid: [2, 2, 1, 0, 1, 1],
        app: "Notes".into(),
    })
    .unwrap();
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
}

#[test]
fn space_rule_waits_for_a_window_to_be_manageable() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.backend.windows.last_mut().unwrap().tileable = false;
    m.refresh();
    assert_eq!(m.backend().space_of[&2], 10, "not known yet");
    m.backend.windows.last_mut().unwrap().tileable = true;
    m.refresh();
    assert_eq!(m.backend().space_of[&2], 20);
    assert_eq!(m.tree().windows(), vec![1]);
}

#[test]
fn space_rule_leaves_windows_that_were_already_open() {
    let mut m = three_spaces();
    m.backend.open(1, "Safari");
    m.backend.open(2, "Terminal");
    m.refresh();
    assert_eq!(m.backend().space_of[&1], 10);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    // Hidden and shown again (closed with the red button) is not new.
    m.backend.minimised.insert(1);
    m.refresh();
    m.backend.minimised.remove(&1);
    m.refresh();
    assert_eq!(m.backend().space_of[&1], 10);
}

#[test]
fn send_moves_the_focused_window_to_a_space() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    m.execute(&Command::parse("send coding").unwrap()).unwrap();
    assert_eq!(m.backend().space_of[&2], 30);
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    assert_eq!(m.backend().focus_calls.last(), Some(&1), "focus stays here");
    m.backend.active = 30;
    m.refresh();
    assert_eq!(m.tree().windows(), vec![2]);

    m.backend.focused = Some(2);
    assert!(
        m.execute(&Command::parse("send 3").unwrap()).is_err(),
        "already there"
    );
    assert!(m.execute(&Command::parse("send 9").unwrap()).is_err());
    assert!(m.execute(&Command::parse("send music").unwrap()).is_err());
}

#[test]
fn space_switches_by_number_or_label() {
    let mut m = three_spaces();
    m.execute(&Command::parse("space web").unwrap()).unwrap();
    assert_eq!(m.backend().active, 20);
    m.execute(&Command::parse("space 3").unwrap()).unwrap();
    assert_eq!(m.backend().active, 30);
    m.execute(&Command::parse("space coding").unwrap()).unwrap();
    assert!(m.execute(&Command::parse("space music").unwrap()).is_err());
    assert!(m.execute(&Command::parse("space 7").unwrap()).is_err());
}

#[test]
fn floating_space_leaves_windows_alone() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    m.execute(&Command::parse("layout general float").unwrap())
        .unwrap();
    assert!(m.tree().is_empty());
    assert_eq!(
        m.backend().frame(1),
        Rect::new(0, 25, 495, 600),
        "left where it was"
    );
    m.backend.open(3, "Safari"); // the Safari rule sends it away
    m.backend.open(4, "Finder");
    m.refresh();
    assert!(m.tree().is_empty(), "new windows float too");
    assert_eq!(m.backend().frame(4), Rect::new(100, 100, 300, 200));
    m.backend.focused = Some(4);
    assert!(m.execute(&Command::ToggleFloat).is_err());
    let list = m.execute(&Command::Label(None)).unwrap();
    assert!(list.starts_with("1\tgeneral\tfloat\tcurrent\n"), "{list}");

    m.execute(&Command::parse("layout 1 bsp").unwrap()).unwrap();
    assert_eq!(m.tree().len(), 3);
}

#[test]
fn resize_in_a_floating_space_goes_by_axis() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    m.execute(&Command::parse("layout general float").unwrap())
        .unwrap();
    m.backend.focused = Some(1);
    let start = m.backend().frame(1);
    let resize = |m: &mut Manager<MockBackend>, cmd: &str| m.execute(&Command::parse(cmd).unwrap());
    resize(&mut m, "resize left 0.1").unwrap();
    assert_eq!(
        m.backend().frame(1),
        Rect::new(start.x, start.y, start.w - 100, start.h)
    );
    resize(&mut m, "resize up 0.1").unwrap();
    assert_eq!(
        m.backend().frame(1),
        Rect::new(start.x, start.y, start.w - 100, start.h - 60)
    );
    resize(&mut m, "resize right 0.1").unwrap();
    resize(&mut m, "resize down 0.1").unwrap();
    assert_eq!(m.backend().frame(1), start);
    assert!(
        resize(&mut m, "resize down 0.1").is_err(),
        "the display's bottom"
    );
}

#[test]
fn floating_space_elsewhere_drops_its_layout() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.active = 30;
    m.backend.open(2, "Notes");
    m.refresh();
    m.backend.active = 10;
    m.refresh();
    assert!(m.space_tree(30).is_some());
    m.execute(&Command::parse("layout coding float").unwrap())
        .unwrap();
    assert!(m.space_tree(30).is_none());
    // Sending a window there does not tile it there.
    m.backend.focused = Some(1);
    m.execute(&Command::parse("send coding").unwrap()).unwrap();
    assert!(m.space_tree(30).is_none());
    m.backend.active = 30;
    m.refresh();
    assert!(m.tree().is_empty());
}

#[test]
fn label_lists_the_spaces() {
    let mut m = three_spaces();
    m.backend.spaces.push(40);
    let out = m.execute(&Command::Label(None)).unwrap();
    assert_eq!(out, "1\tgeneral\tcurrent\n2\tweb\n3\tcoding\n4\t-\n");
}

#[test]
fn size_rounding_without_drag_is_ignored() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    // A terminal rounds itself to its character grid: no mouse involved.
    m.backend.set_frame(1, Rect::new(0, 25, 488, 596));
    m.refresh();
    m.refresh();
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn config_and_rule_commands() {
    let cmd = |s: &str| Command::parse(s).unwrap();
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Finder");
    m.refresh();

    m.execute(&cmd("config gap 20")).unwrap();
    assert_eq!(m.backend().frame(2).x, 510);
    assert_eq!(m.execute(&cmd("config gap")), Ok("20\n".into()));
    assert!(m.execute(&cmd("config gap -3")).is_err());
    assert_eq!(m.config().gap, 20);

    m.execute(&cmd("config animation on")).unwrap();
    assert_eq!(m.config().animation_duration, crate::config::ANIMATION);

    m.execute(&cmd("rule float Finder")).unwrap();
    assert_eq!(m.tree().windows(), vec![1]);
    settle(&mut m);
    assert_eq!(m.backend().frame(1).w, 1000);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1], "stays floating");
    m.execute(&cmd("rule tile Finder")).unwrap();
    m.refresh();
    assert_eq!(m.tree().len(), 2);
}

/// The user's case: Terminal (1) over Finder (3) on the left, Claude (2)
/// on the right, with the column border dragged to x = 600.
fn desk_on_first_space() -> Manager<MockBackend> {
    let mut m = three_windows();
    drag(&mut m, 2, Rect::new(600, 25, 400, 600));
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 590, 295));
    m
}

fn frames(m: &Manager<MockBackend>) -> Vec<Rect> {
    (1..=3).map(|id| m.backend().frame(id)).collect()
}

#[test]
fn each_space_keeps_its_own_layout() {
    let mut m = desk_on_first_space();
    let desk = frames(&m);
    let tree = m.tree().clone();

    // Go to Space 2 and open a window there: it gets the whole screen.
    m.backend.active = 2;
    m.refresh();
    assert!(m.tree().is_empty());
    m.backend.open(4, "Safari");
    m.refresh();
    settle(&mut m);
    assert_eq!(m.backend().frame(4), Rect::new(0, 25, 1000, 600));
    assert_eq!(m.space_tree(0), Some(&tree), "the first Space is untouched");

    // Back to the first Space: everything is where it was.
    m.backend.active = 0;
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree(), &tree);
    assert_eq!(frames(&m), desk);
    assert_eq!(m.space_tree(2).unwrap().windows(), vec![4]);
}

#[test]
fn switch_animation_does_not_mix_spaces() {
    let mut m = desk_on_first_space();
    let tree = m.tree().clone();
    m.backend.active = 2;
    m.backend.open(4, "Safari");
    m.backend.active = 0;
    m.refresh();

    // macOS already reports Space 2, but the screen still lists the first.
    m.backend.active = 2;
    m.backend.screen_space = Some(0);
    m.refresh();
    m.refresh();
    assert!(
        m.tree().is_empty(),
        "first-Space windows must not join Space 2"
    );
    assert_eq!(m.space_tree(0), Some(&tree));
    // And the other way round: Space 2 is not on screen yet.
    m.backend.screen_space = None;
    m.refresh();
    assert_eq!(m.tree().windows(), vec![4]);

    m.backend.active = 0;
    m.backend.screen_space = Some(2);
    m.refresh();
    assert_eq!(m.tree(), &tree, "not on screen yet is not minimised");
    m.backend.screen_space = None;
    m.refresh();
    assert_eq!(m.tree(), &tree);
}

#[test]
fn window_moved_to_another_space_follows_it() {
    let mut m = desk_on_first_space();
    // The user sends Finder to Space 2.
    m.backend.space_of.insert(3, 2);
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(1).h, 600, "Terminal takes Finder's place");
    m.backend.active = 2;
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![3]);
    assert_eq!(m.backend().frame(3), Rect::new(0, 25, 1000, 600));
}

#[test]
fn closing_a_window_on_another_space() {
    let mut m = desk_on_first_space();
    m.backend.active = 2;
    m.refresh();
    m.backend.close(3);
    m.refresh();
    m.backend.active = 0;
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 590, 600));
}

#[test]
fn minimised_windows_leave_and_come_back() {
    let mut m = desk_on_first_space();
    m.backend.minimised.insert(3);
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(1).h, 600);
    m.backend.minimised.remove(&3);
    m.backend.focused = Some(1);
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().len(), 3);
}

#[test]
fn raise_floating_brings_floats_forward() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Calculator"); // in float_apps by default
    m.backend.open(3, "Safari");
    m.backend.open(4, "Notes");
    m.refresh();
    // The user floats Notes by hand.
    m.backend.focused = Some(4);
    m.execute(&Command::ToggleFloat).unwrap();
    assert_eq!(m.tree().windows(), vec![1, 3]);

    // Notes is focused, so it is raised last and stays on top.
    m.execute(&Command::RaiseFloating).unwrap();
    assert_eq!(m.backend().focus_calls, vec![2, 4]);

    m.backend.focus_calls.clear();
    m.backend.focused = Some(1);
    m.execute(&Command::RaiseFloating).unwrap();
    assert_eq!(m.backend().focus_calls, vec![2, 4]);
}

#[test]
fn new_window_splits_the_window_focused_before_its_app_jumped_in() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.refresh();
    assert_eq!(m.focused, Some(2));
    // A shortcut opens a Terminal window: Terminal comes to the front,
    // its old window takes focus, then the new one appears.
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.open(3, "Terminal");
    m.refresh();
    // Terminal's window keeps its half; Safari's half is split.
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert!(m.backend().frame(3).x >= 505, "{:?}", m.backend().frame(3));

    // Long after a focus change, the focused window is split as usual.
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Safari");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    m.tick(2.0);
    m.backend.open(3, "Terminal");
    m.refresh();
    assert_eq!(m.backend().frame(3).x, 0, "Terminal's window is split");
}

#[test]
fn bind_adds_hotkeys() {
    let mut m = manager(0.0);
    let bind = |m: &mut Manager<MockBackend>, line: &str| m.execute(&Command::parse(line).unwrap());
    assert!(bind(&mut m, "bind alt - left  : cberry focus left").is_ok());
    assert!(bind(&mut m, "bind shift + alt - 1 : cberry send 1").is_ok());
    assert!(bind(&mut m, "bind alt - : broken").is_err());
    assert_eq!(
        bind(&mut m, "bind").unwrap(),
        "alt - left  : cberry focus left\nshift + alt - 1 : cberry send 1\n"
    );
}

#[test]
fn raise_floating_without_floats() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.refresh();
    assert!(m.execute(&Command::RaiseFloating).is_err());
    assert!(m.backend().focus_calls.is_empty());
}

#[test]
fn closed_window_is_replaced_at_once() {
    for speed in [0.42, 0.0] {
        let mut m = manager(speed);
        m.backend.open(1, "Terminal");
        m.backend.open(2, "Safari");
        m.refresh();
        settle(&mut m);
        // Safari closes: the event arrives while its window is still in
        // the window list, playing the close animation.
        m.backend.events.push(WindowEvent::Destroyed(2));
        assert!(!m.handle_events());
        assert_eq!(m.tree().windows(), vec![1]);
        if speed > 0.0 {
            assert!(m.is_animating(), "slides into the gap");
            m.tick(1.0 / 60.0);
            assert!(m.backend().frame(1).w > 495);
            settle(&mut m);
        } else {
            assert!(!m.is_animating(), "animation 0: no animation");
        }
        assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
        // Polls during the close animation must not tile it again.
        m.refresh();
        m.refresh();
        assert_eq!(m.tree().windows(), vec![1]);
        m.backend.close(2);
        m.refresh();
        assert!(m.closed.is_empty(), "forgotten once really gone");
    }
}

#[test]
fn window_hidden_on_close_is_tiled_when_shown_again() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Claude");
    m.refresh();
    // The red button: the app reports the window destroyed but only
    // hides it, so it stays in the list of all windows.
    m.backend.events.push(WindowEvent::Destroyed(2));
    m.handle_events();
    m.refresh();
    m.backend.minimised.insert(2);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1]);
    // Reopened from the Dock: the very same window comes back.
    m.backend.minimised.remove(&2);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
}

#[test]
fn closing_on_another_space_by_event() {
    let mut m = desk_on_first_space();
    m.backend.active = 2;
    m.refresh();
    m.backend.events.push(WindowEvent::Destroyed(3));
    m.handle_events();
    m.backend.active = 0;
    m.backend.close(3);
    m.refresh();
    settle(&mut m);
    assert_eq!(m.tree().windows(), vec![1, 2]);
}

#[test]
fn change_events_ask_for_a_refresh() {
    let mut m = manager(0.0);
    m.backend.events.push(WindowEvent::Changed);
    assert!(m.handle_events());
    assert!(!m.handle_events());
}

#[test]
fn area_change_relayouts() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.area = Rect::new(0, 0, 800, 500);
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 0, 800, 500));
}
#[test]
fn a_window_makes_room_before_its_neighbour_grows_into_it() {
    for (grow, dir) in [(1, Direction::Right), (2, Direction::Left)] {
        let mut m = manager(0.42);
        m.backend.open(1, "a");
        m.refresh();
        m.backend.open(2, "b");
        m.refresh();
        settle(&mut m);
        m.backend.focused = Some(grow);
        m.refresh();
        m.execute(&Command::Resize(dir, Some(0.2))).unwrap();
        for _ in 0..5 {
            m.backend.writes.clear();
            m.tick(1.0 / 60.0);
            let shrink = 3 - grow;
            let order = &m.backend().writes;
            assert_eq!(order.len(), 2, "{order:?}");
            assert_eq!(order[0], shrink, "window {shrink} goes first: {order:?}");
        }
    }
}
#[test]
fn an_animation_lands_with_a_final_write() {
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.refresh();
    m.backend.open(2, "b");
    m.refresh();
    settle(&mut m);
    m.backend.focused = Some(1);
    m.refresh();
    m.backend.writes.clear();
    m.backend.in_flight.clear();
    m.execute(&Command::Resize(Direction::Right, Some(0.2)))
        .unwrap();
    settle(&mut m);
    let b = m.backend();
    for id in [1, 2] {
        let mine: Vec<bool> = b
            .writes
            .iter()
            .zip(&b.in_flight)
            .filter(|(w, _)| **w == id)
            .map(|(_, f)| *f)
            .collect();
        assert!(mine.len() > 3, "window {id} animates: {mine:?}");
        assert!(mine[..mine.len() - 1].iter().all(|f| *f), "{mine:?}");
        assert!(
            !mine.last().unwrap(),
            "window {id} lands with a final write"
        );
    }
}
#[test]
fn a_move_asks_for_a_look_only_when_cberry_is_not_the_one_moving() {
    let mut m = manager(0.42);
    m.backend.open(1, "a");
    m.refresh();
    settle(&mut m);
    // Idle: the user or the app moved the window.
    m.backend.events.push(WindowEvent::Moved(1));
    assert!(m.handle_events(), "an outside move is looked at");
    // Animating: cberry's own frames; the end of the animation looks.
    m.backend.open(2, "b");
    m.refresh();
    assert!(m.is_animating());
    m.backend.events.push(WindowEvent::Moved(1));
    assert!(!m.handle_events(), "cberry's own moves are not");
    settle(&mut m);
    // The mouse is down: the user is dragging; the release looks.
    m.backend.mouse = true;
    m.backend.events.push(WindowEvent::Moved(1));
    assert!(!m.handle_events(), "a drag is not, until the release");
    m.backend.mouse = false;
    // Anything else always is.
    m.backend.events.push(WindowEvent::Changed);
    assert!(m.handle_events());
}
#[test]
fn every_new_window_is_tiled_even_when_it_does_not_fit() {
    let mut m = manager(0.0);
    open_many(&mut m, 1, 12, "Terminal", (300, 180));
    assert_eq!(m.tree().len(), 12, "all tiled: {:?}", m.tree().windows());
    assert!(m.floating.is_empty(), "none floats: {:?}", m.floating);
}

#[test]
fn a_window_too_big_for_its_half_stays_tiled() {
    // Each Terminal is a little too big for its half: it keeps its place
    // in the layout all the same.
    let mut m = manager(0.0);
    open_many(&mut m, 1, 1, "Safari", (0, 0));
    open_many(&mut m, 2, 1, "Notes", (0, 0));
    open_many(&mut m, 3, 1, "Notes", (0, 0));
    open_many(&mut m, 4, 1, "Terminal", (200, 150));
    open_many(&mut m, 5, 1, "Terminal", (200, 150));
    for _ in 0..5 {
        m.tick(1.0);
        m.refresh();
    }
    assert!(m.tree().contains(5), "{:?}", m.tree().windows());
    assert!(m.floating.is_empty());
    // So does the next one.
    m.backend.focused = Some(4);
    m.refresh();
    open_many(&mut m, 6, 1, "Terminal", (200, 150));
    assert!(m.tree().contains(6));
}
#[test]
fn a_closing_window_leaves_at_once_beside_a_window_on_every_space() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.open(2, "Terminal");
    m.refresh();
    // A floating window on every Space, listed as on another one.
    m.backend.open(9, "Notes");
    m.backend.space_of.insert(9, 20);
    m.backend.sticky.insert(9);
    m.execute(&Command::parse("rule float Notes").unwrap())
        .unwrap();
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    // Window 2 closes: gone from the screen, still listed while it fades.
    m.backend.fading.insert(2);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1], "no wait for the fade");
}
#[test]
fn animation_frames_follow_the_display() {
    let mut m = manager(0.42);
    let ms = |m: &mut Manager<MockBackend>| m.frame_interval().as_secs_f64() * 1000.0;
    assert!(
        (ms(&mut m) - 8.33).abs() < 0.01,
        "120 a second when unknown"
    );
    m.backend.frame_rate = Some(60.0);
    assert!((ms(&mut m) - 16.67).abs() < 0.01);
    m.backend.frame_rate = Some(120.0);
    assert!((ms(&mut m) - 8.33).abs() < 0.01);
    m.backend.frame_rate = Some(1000.0);
    assert!((ms(&mut m) - 4.17).abs() < 0.01, "no faster than 240");
}
#[test]
fn a_window_that_never_fits_does_not_keep_cberry_looking() {
    // Too big for its half from the start: nothing to go back to.
    let mut m = manager(0.0);
    m.backend.open(1, "Claude");
    m.backend.min.insert(1, (700, 0));
    m.refresh();
    m.backend.open(2, "Terminal");
    for _ in 0..4 {
        m.refresh();
        settle(&mut m);
    }
    assert!(m.refused.contains_key(&1));
    assert!(!m.wants_another_look(), "learned, and done looking");
}

#[test]
fn a_window_that_will_not_shrink_is_not_squeezed_under_its_neighbour() {
    // Claude (1) on the left will not get narrower than 400 points.
    let mut m = manager(0.0);
    m.backend.open(1, "Claude");
    m.backend.min.insert(1, (400, 0));
    m.refresh();
    m.backend.open(2, "Terminal");
    m.refresh();
    m.refresh();
    assert_eq!(m.slots()[0].1.w, 495);
    m.backend.focused = Some(2);
    m.refresh();
    // Too far: Claude stays 400 wide, under the Terminal. A look later
    // the border goes back.
    m.execute(&Command::Resize(Direction::Left, Some(0.2)))
        .unwrap();
    for _ in 0..3 {
        settle(&mut m);
        m.refresh();
    }
    settle(&mut m);
    assert_eq!(m.slots()[0].1.w, 495, "back where it fitted");
    let (one, two) = (m.backend().frame(1), m.backend().frame(2));
    assert!(one.max_x() <= two.x, "side by side: {one:?} {two:?}");
    // And for a while, no resize squeezes it again; one that leaves it
    // room still goes.
    assert!(
        m.execute(&Command::Resize(Direction::Left, Some(0.2)))
            .is_err()
    );
    m.execute(&Command::Resize(Direction::Left, Some(0.05)))
        .unwrap();
    assert!(m.slots()[0].1.w >= 400, "with the gap kept");
    let (one, two) = (m.backend().frame(1), m.backend().frame(2));
    assert!(one.max_x() + 10 <= two.x, "{one:?} {two:?}");
    // The Terminal may be squeezed as before.
    m.execute(&Command::Resize(Direction::Right, Some(0.3)))
        .unwrap();
    assert!(m.slots()[1].1.w < 400);
}

fn run(m: &mut Manager<MockBackend>, line: &str) -> Result<String, String> {
    m.execute(&Command::parse(line).unwrap())
}

#[test]
fn next_and_prev_go_round_the_spaces() {
    let mut m = three_spaces();
    run(&mut m, "space next").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 20);
    run(&mut m, "space next").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 30);
    run(&mut m, "space next").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 10, "round to the first");
    run(&mut m, "space prev").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 30, "round to the last");
}

#[test]
fn recent_goes_back_and_forth() {
    let mut m = three_spaces();
    m.refresh();
    assert!(run(&mut m, "space recent").is_err());
    run(&mut m, "space 3").unwrap();
    m.refresh();
    run(&mut m, "space recent").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 10);
    run(&mut m, "space recent").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 30);
}

#[test]
fn a_label_named_next_wins_over_the_word() {
    let mut m = three_spaces();
    run(&mut m, "label 3 next").unwrap();
    run(&mut m, "space next").unwrap();
    m.refresh();
    assert_eq!(m.active_space(), 30);
}

#[test]
fn send_next_moves_the_window_one_space_on() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    run(&mut m, "send next").unwrap();
    assert_eq!(m.backend().space_of[&1], 20);
}

#[test]
fn a_carry_ends_on_the_new_space() {
    let mut m = three_spaces();
    m.backend.carries = true;
    m.backend.open(1, "Terminal");
    m.refresh();
    run(&mut m, "send 2").unwrap();
    assert_eq!(m.backend().active, 20);
    assert_eq!(m.backend().focused, Some(1));
}

#[test]
fn landing_on_a_space_gives_its_last_window_the_keyboard() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.active = 20;
    m.refresh();
    m.backend.open(2, "Notes");
    m.refresh();
    // Back to Space 1, with macOS leaving the focus on Notes.
    m.backend.active = 10;
    m.backend.focus_calls.clear();
    m.refresh();
    assert_eq!(m.backend().focus_calls, [1]);
}

#[test]
fn landing_leaves_a_window_that_just_opened_alone() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    m.backend.active = 20;
    m.refresh();
    m.backend.open(2, "Notes");
    m.refresh();
    m.backend.active = 10;
    m.backend.open(3, "Mail"); // focused, and not tiled yet
    m.backend.focus_calls.clear();
    m.refresh();
    assert!(m.backend().focus_calls.is_empty());
}

#[test]
fn a_rule_does_not_carry_with_rule_carry_off() {
    let mut m = three_spaces();
    m.backend.carries = true;
    run(&mut m, "rule space 2 Safari").unwrap();
    run(&mut m, "config rule_carry off").unwrap();
    m.refresh();
    m.backend.open(1, "Safari");
    m.refresh();
    assert_eq!(m.backend().active, 10, "the user stays");
    assert_eq!(m.backend().space_of[&1], 10);
    assert_eq!(m.tree().windows(), vec![1], "tiled here instead");
}

#[test]
fn a_rule_carries_by_default() {
    let mut m = three_spaces();
    m.backend.carries = true;
    run(&mut m, "rule space 2 Safari").unwrap();
    m.refresh();
    m.backend.open(1, "Safari");
    m.refresh();
    assert_eq!(m.backend().space_of[&1], 20);
}

#[test]
fn query_json_lists_the_windows() {
    let mut m = manager(0.0);
    assert_eq!(run(&mut m, "query --json").unwrap(), "[]\n");
    m.backend.open(1, "Term\"inal");
    m.refresh();
    assert_eq!(
        run(&mut m, "query --json").unwrap(),
        "[{\"id\":1,\"app\":\"Term\\\"inal\",\"x\":0,\"y\":25,\"w\":1000,\"h\":600,\
             \"state\":\"tiled\",\"focused\":true}]\n"
    );
}

#[test]
fn the_daemon_says_its_version() {
    let mut m = manager(0.0);
    assert_eq!(
        run(&mut m, "daemon-version").unwrap().trim(),
        env!("CARGO_PKG_VERSION")
    );
}

fn bordered() -> Manager<MockBackend> {
    let mut m = manager(0.42);
    run(&mut m, "config border on").unwrap();
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    settle(&mut m);
    m.refresh();
    m.pump();
    m
}

#[test]
fn no_border_unless_asked_for() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.refresh();
    m.pump();
    assert_eq!(m.backend().border_calls, 0);
}

#[test]
fn the_border_goes_round_the_focused_window() {
    let m = bordered();
    let border = m.backend().border.unwrap();
    assert_eq!(border.window, 2);
    assert_eq!(border.rect, m.backend().frame(2));
}

#[test]
fn the_border_follows_focus() {
    let mut m = bordered();
    m.backend.focused = Some(1);
    m.refresh();
    m.pump();
    assert_eq!(m.backend().border.unwrap().window, 1);
}

#[test]
fn the_border_moves_with_the_window_in_flight() {
    let mut m = bordered();
    m.backend.close(1);
    m.refresh();
    m.tick(1.0 / 60.0);
    m.tick(1.0 / 60.0);
    m.pump();
    assert!(m.is_animating());
    assert_eq!(m.backend().border.unwrap().rect, m.backend().frame(2));
}

#[test]
fn a_still_border_is_left_alone() {
    let mut m = bordered();
    let calls = m.backend().border_calls;
    for _ in 0..10 {
        m.pump();
    }
    assert_eq!(m.backend().border_calls, calls);
}

#[test]
fn the_border_goes_when_turned_off_or_the_window_closes() {
    let mut m = bordered();
    m.backend.close(2);
    m.backend.close(1);
    m.backend.focused = None;
    m.refresh();
    m.pump();
    assert_eq!(m.backend().border, None);
    let mut m = bordered();
    run(&mut m, "config border off").unwrap();
    m.pump();
    assert_eq!(m.backend().border, None);
}

#[test]
fn the_border_follows_a_window_dragged_by_its_title_bar_at_full_speed() {
    let mut m = bordered();
    let frame = m.backend().frame(2);
    assert!(!m.is_held());
    m.backend.mouse = true;
    m.backend
        .server_frames
        .insert(2, Rect::new(40, 50, 300, 200));
    m.pump();
    assert!(m.is_held(), "frames follow the display");
    m.backend
        .server_frames
        .insert(2, Rect::new(70, 45, 300, 200));
    m.pump();
    let moved = Rect::new(frame.x + 30, frame.y - 5, frame.w, frame.h);
    assert_eq!(m.backend().border.unwrap().rect, moved);
    // A look at the windows mid-drag does not count the move twice.
    m.frames.insert(2, moved);
    m.pump();
    assert_eq!(m.backend().border.unwrap().rect, moved);
    m.frames.insert(2, frame);
    m.backend.mouse = false;
    m.pump();
    assert!(!m.is_held());
    assert_eq!(m.backend().border.unwrap().rect, frame);
}

#[test]
fn a_click_leaves_the_border_where_it_is() {
    let mut m = bordered();
    let before = m.backend().border;
    let calls = m.backend().border_calls;
    // The window server's frame is a little off from the known one.
    let f = m.backend().frame(2);
    let off = Rect::new(f.x + 2, f.y - 1, f.w, f.h + 3);
    m.backend.mouse = true;
    m.backend.server_frames.insert(2, off);
    m.pump();
    m.pump();
    assert_eq!(m.backend().border, before);
    assert_eq!(m.backend().border_calls, calls);
}

#[test]
fn an_app_can_have_corners_of_its_own() {
    let mut m = bordered();
    assert_eq!(m.backend().border.unwrap().radius, 12);
    run(&mut m, "rule border_radius 0 Notes").unwrap();
    m.pump();
    assert_eq!(m.backend().border.unwrap().radius, 0);
    m.backend.focused = Some(1);
    m.refresh();
    m.pump();
    assert_eq!(m.backend().border.unwrap().radius, 12);
}

#[test]
fn float_at_a_cell_goes_there_and_back() {
    let mut m = manager(0.0);
    m.backend.open(1, "Terminal");
    m.backend.open(2, "Notes");
    m.refresh();
    let tiled = m.backend().frame(2);
    m.backend.focused = Some(2);
    run(&mut m, "float 6:6:1:1:4:4").unwrap();
    assert_eq!(m.tree().windows(), vec![1]);
    assert_eq!(m.backend().frame(2), Rect::new(166, 125, 667, 400));
    m.refresh();
    m.backend.focused = Some(2);
    run(&mut m, "float 6:6:1:1:4:4").unwrap();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    assert_eq!(m.backend().frame(2), tiled);
}

#[test]
fn zoom_covers_the_screen_for_a_floating_window_and_back() {
    let mut m = manager(0.0);
    m.backend.open(1, "Calculator");
    m.refresh();
    m.backend.focused = Some(1);
    let before = m.backend().frame(1);
    run(&mut m, "zoom").unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    run(&mut m, "zoom").unwrap();
    assert_eq!(m.backend().frame(1), before);
}

#[test]
fn a_floating_window_moved_after_zoom_zooms_afresh() {
    let mut m = manager(0.0);
    m.backend.open(1, "Calculator");
    m.refresh();
    m.backend.focused = Some(1);
    run(&mut m, "zoom").unwrap();
    run(&mut m, "grid 2:2:0:0:1:1").unwrap();
    let cell = m.backend().frame(1);
    run(&mut m, "zoom").unwrap();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 1000, 600));
    run(&mut m, "zoom").unwrap();
    assert_eq!(m.backend().frame(1), cell);
}

#[test]
fn query_spaces_lists_the_spaces_of_the_display() {
    let mut m = three_spaces();
    m.backend.open(1, "Terminal");
    m.refresh();
    assert_eq!(
        run(&mut m, "query --spaces").unwrap(),
        "[{\"index\":1,\"label\":\"general\",\"focused\":true,\"float\":false,\
             \"windows\":1},\
             {\"index\":2,\"label\":\"web\",\"focused\":false,\"float\":false,\
             \"windows\":0},\
             {\"index\":3,\"label\":\"coding\",\"focused\":false,\"float\":false,\
             \"windows\":0}]\n"
    );
}

#[test]
fn the_border_hides_while_fingers_switch_spaces() {
    let mut m = bordered();
    assert!(m.backend().border.is_some());
    m.backend.swiping = true;
    m.pump();
    assert_eq!(m.backend().border, None);
    m.backend.swiping = false;
    m.pump();
    assert!(m.backend().border.is_some());
}

#[test]
fn windows_kept_short_for_a_stuck_dock_fill_their_slots_once_it_clears() {
    let mut m = manager(0.0);
    m.backend.open(1, "a");
    m.backend.open(2, "b");
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));

    // macOS keeps room for the hidden Dock; apps stop short of it.
    m.backend.dock_stuck = true;
    m.backend.max_bottom = Some(520);
    for w in &mut m.backend.windows {
        w.frame.h = 495;
    }
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 495));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 495));

    // A look while it lasts changes nothing.
    let writes = m.backend().writes.len();
    m.refresh();
    assert_eq!(m.backend().writes.len(), writes);

    // It clears: the windows get their whole slots back.
    m.backend.dock_stuck = false;
    m.backend.max_bottom = None;
    m.refresh();
    assert_eq!(m.backend().frame(1), Rect::new(0, 25, 495, 600));
    assert_eq!(m.backend().frame(2), Rect::new(505, 25, 495, 600));
}

#[test]
fn focus_follows_mouse_stops_at_a_popup_of_the_focused_app() {
    let mut m = ffm();
    m.backend.open(1, "WhatsApp");
    m.backend.open(2, "Telegram");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    assert_eq!(m.tree().windows(), vec![1, 2]);
    // WhatsApp's emoji pop-up (or PowerPoint's presenter overlay): not
    // a window cberry manages, and reaching over Telegram's half.
    m.backend.windows.insert(
        0,
        WindowInfo {
            id: 60,
            frame: Rect::new(400, 200, 250, 150),
            app: "WhatsApp".into(),
            tileable: false,
            movable: false,
        },
    );
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.1);
    hover(&mut m, (550.0, 250.0), 0.3);
    assert!(
        m.backend().focus_calls.is_empty(),
        "Telegram behind the pop-up"
    );
    hover(&mut m, (700.0, 500.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2]);
}

#[test]
fn focus_follows_mouse_waits_for_a_popup_not_yet_seen() {
    let mut m = ffm();
    m.backend.open(1, "WhatsApp");
    m.backend.open(2, "Telegram");
    m.refresh();
    m.backend.focused = Some(1);
    m.refresh();
    hover(&mut m, (100.0, 300.0), 0.1);
    // The pop-up opens, and the pointer is on it before cberry has
    // looked at the window list again.
    m.backend.windows.insert(
        0,
        WindowInfo {
            id: 60,
            frame: Rect::new(400, 200, 250, 150),
            app: "WhatsApp".into(),
            tileable: false,
            movable: false,
        },
    );
    hover(&mut m, (550.0, 250.0), 0.6);
    assert!(
        m.backend().focus_calls.is_empty(),
        "Telegram behind the pop-up"
    );
    m.refresh();
    hover(&mut m, (551.0, 250.0), 0.6);
    assert!(m.backend().focus_calls.is_empty());
    hover(&mut m, (700.0, 500.0), 0.3);
    assert_eq!(m.backend().focus_calls, vec![2]);
}

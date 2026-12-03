//! Ties the BSP tree, the motion of windows and a window-system backend
//! together.

use std::collections::{HashMap, HashSet};

use log::{debug, info, warn};

use crate::bsp::{self, BspTree, Reshape, Spot, WinId};
use crate::command::{Command, DisplayTarget, Zoom};
use crate::config::{Config, MouseAction, app_matches};
use crate::geometry::{Direction, Rect};
use crate::motion::Mover;
use crate::platform::{
    Backend, Border, Display, Modifier, MouseButton, Overlay, WindowEvent, WindowInfo,
};

mod commands;
mod describe;
mod drag;
mod layout;
mod pointer;
mod scratchpad;
mod spaces;
mod sync;

/// The layout of a Space (virtual desktop) other than the current one: on
/// another display, or not on screen.
#[derive(Debug, Default)]
struct SpaceState {
    tree: BspTree,
    focused: Option<WinId>,
    zoomed: Option<(WinId, Zoom)>,
}

pub struct Manager<B: Backend> {
    backend: B,
    config: Config,
    /// Layout of the current Space: the one on the display with the focused
    /// window, which commands act on. `spaces` holds the others, those
    /// other displays show included.
    tree: BspTree,
    active_space: u64,
    /// The displays tiled, the main one first, from the last look.
    displays: Vec<Display>,
    spaces: HashMap<u64, SpaceState>,
    mover: Mover,
    /// Last frame each window was seen at or sent to.
    frames: HashMap<WinId, Rect>,
    apps: HashMap<WinId, String>,
    /// Windows the user took out of the layout.
    floating: HashSet<WinId>,
    /// Where each floating window `cberry zoom` grew was before.
    float_zooms: HashMap<WinId, Rect>,
    /// Where windows sat in a layout before floating or going to another
    /// Space, and the Space of that layout, to take that place again when
    /// they tile: kept only until then.
    spots: HashMap<WinId, (u64, Spot)>,
    /// Windows reported closed that may still show up in the window list
    /// during their close animation; they must not be tiled again. Some
    /// apps (Electron ones like Claude or Slack) only hide a window closed
    /// with the red button and show the same window again when reopened,
    /// so a window is forgotten here as soon as it leaves the screen.
    closed: HashSet<WinId>,
    /// Last focused window that is part of the layout; new windows split it.
    focused: Option<WinId>,
    /// The ring on screen, if any.
    shown_border: Option<Border>,
    /// The ring is following a window the user holds by its title bar.
    border_tracking: bool,
    /// That window at the press: its frame by the window server, and the
    /// one the ring knew.
    border_press: Option<(WinId, Rect, Rect)>,
    /// The drop highlight on screen, if any.
    shown_overlay: Option<Overlay>,
    /// The Space shown before the current one, for `space recent`.
    previous_space: Option<u64>,
    /// What the system last said had focus; see `sync_focus`.
    reported_focus: Option<WinId>,
    /// The window focused before the system's focus last moved, and when
    /// (`clock`): see `split_target`.
    focus_moved: Option<(WinId, f64)>,
    /// The window last sent to another Space, the Space, and when: going
    /// after it right away is meant to find it in focus.
    sent: Option<(WinId, u64, std::time::Instant)>,
    /// A window that must end up focused, until when, and when to try next:
    /// macOS hands focus around for a moment after a Space switch.
    holding_focus: Option<(WinId, std::time::Instant, std::time::Instant)>,
    /// When the focused window's frame was last read again.
    frame_checked: Option<std::time::Instant>,
    /// The scratchpad being started: its window is shown when it appears.
    scratch_starting: Option<String>,
    /// The window of each scratchpad.
    scratch_windows: HashMap<String, WinId>,
    /// The Spaces on screen when scratchpads were last looked at.
    scratch_spaces: Vec<u64>,
    /// A scratchpad left behind, to hide once it no longer has focus, or at
    /// the time given.
    scratch_closing: Option<(WinId, std::time::Instant)>,
    /// What had focus before a scratchpad took it.
    scratch_before: Option<WinId>,
    /// The window `cberry zoom` grew over the others on this Space, if any.
    zoomed: Option<(WinId, Zoom)>,
    area: Rect,
    /// Left mouse button state at the previous frame.
    mouse_was_down: bool,
    /// What the user is doing with the mouse, while the button is held.
    drag: Drag,
    /// Window frames at the last poll before the mouse button went down,
    /// so a drag can be told apart from windows that never match their
    /// slot exactly (apps that round their size to a character grid).
    before_drag: HashMap<WinId, Rect>,
    /// Windows on screen, front to back, from the last poll.
    stack: Vec<WinId>,
    /// Those of them that are real document windows cberry can manage (the
    /// rest: dialogs, and the invisible helper windows many apps and tools
    /// keep on screen).
    manageable: HashSet<WinId>,
    /// Those of them cberry can move, though perhaps not resize.
    movable: HashSet<WinId>,
    /// The modifier last given to the backend.
    mouse_modifier: Option<Modifier>,
    /// The gesture button at the previous frame.
    gesture_was: Option<MouseButton>,
    /// Seconds since start, advanced by `tick`.
    clock: f64,
    /// Focus follows mouse: the pointer at the last frame, the window under
    /// it, and the window it entered and since when, until focused.
    last_cursor: Option<(f32, f32)>,
    under: Option<WinId>,
    hover: Option<(WinId, f64)>,
    /// Windows seen before (all that existed at the first poll, then every
    /// one that came on screen), so Space rules only move new windows.
    seen: HashSet<WinId>,
    synced: bool,
    /// Windows that would not shrink to their slot lately: the smallest
    /// width and height each kept, and when. Resizes do not squeeze them
    /// below that for `REFUSAL_MEMORY`, so they do not slide under their
    /// neighbours.
    refused: HashMap<WinId, (i32, i32, std::time::Instant)>,
    /// Windows seen bigger than the slot they were given, at what size,
    /// and since when: one shrinking is on its way (an app takes a moment
    /// over a size), one that stays put has refused it.
    oversized: HashMap<WinId, ((i32, i32), std::time::Instant)>,
    /// The layouts before the last resizes, latest last, to step back to if
    /// they squeezed a window below what it takes.
    fit_back: Vec<BspTree>,
    /// macOS kept room for the hidden Dock at the last look.
    dock_stuck: bool,
    /// Looking at the windows a hand resize left.
    by_hand: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    /// The button went down over a tiled window; it may be moved or resized.
    Pressed(WinId),
    /// The window is being moved by its title bar. `target` is the window
    /// under the pointer, which it would swap with if dropped now, or split
    /// on `side` (a window on another display).
    Moving {
        win: WinId,
        target: Option<WinId>,
        side: Option<Direction>,
    },
    /// Something else (a resize, a click, a drag outside tiled windows).
    Other,
    /// A window moved or resized with the modifier held, grabbed anywhere.
    Gesture(Grab),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Grab {
    win: WinId,
    button: MouseButton,
    action: MouseAction,
    /// Pointer and window frame when the button went down.
    start: (f32, f32),
    frame: Rect,
    /// Part of the layout (rather than a floating window).
    tiled: bool,
    /// For a resize, the edges that follow the pointer: the ones nearest to
    /// where the window was grabbed.
    horizontal: Direction,
    vertical: Direction,
    /// For a tiled window being moved, the window it would swap with.
    target: Option<WinId>,
    /// With the insert modifier held, the side of `target` it would go to
    /// instead, splitting that window.
    side: Option<Direction>,
    /// The pointer has gone further than a click's wobble.
    moved: bool,
}

/// How long the pointer must rest on a window before focus follows it, in
/// seconds, so crossing windows on the way somewhere does not focus them.
const FOCUS_FOLLOWS_MOUSE_DELAY: f64 = 0.1;
/// The same for a tiled window partly under a floating one, which focusing
/// would bury: long enough that passing over it to reach the floating
/// window does not.
const FOCUS_OVER_FLOAT_DELAY: f64 = 0.4;

/// How soon after a window is sent to a Space going there brings it focus.
const FOLLOW_SENT: std::time::Duration = std::time::Duration::from_secs(2);
/// How often the focused window's frame is read again, and how far off the
/// one known may be.
const FRAME_CHECK: std::time::Duration = std::time::Duration::from_millis(100);
const FRAME_SLACK: i32 = 2;
/// How long after that the window is kept in focus, and how often it is looked at.
const HOLD_FOCUS: std::time::Duration = std::time::Duration::from_millis(500);
const HOLD_FOCUS_RETRY: std::time::Duration = std::time::Duration::from_millis(30);
/// The most a scratchpad left behind waits for focus to go elsewhere.
const SCRATCH_CLOSE_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// How long a window that would not shrink is not squeezed again.
const REFUSAL_MEMORY: std::time::Duration = std::time::Duration::from_secs(5);
/// How much bigger than its slot a window may stay and not count as
/// refusing it: terminals round their size up to whole cells.
const REFUSAL_SLACK: i32 = 12;
/// How long a window must stay bigger than its slot, at the same size, to
/// have refused it.
const REFUSAL_PROOF: std::time::Duration = if cfg!(test) {
    std::time::Duration::ZERO
} else {
    std::time::Duration::from_millis(150)
};

/// The smallest a window can be resized to by a mouse gesture.
const MIN_GESTURE_SIZE: i32 = 50;

/// Frame differences below this many points are noise (e.g. apps rounding
/// their size to a character grid), not a user's drag.
const DRAG_THRESHOLD: i32 = 4;

impl<B: Backend> Manager<B> {
    pub fn new(backend: B, config: Config) -> Self {
        Self {
            mover: Mover::new(config.animation_duration),
            backend,
            config,
            tree: BspTree::new(),
            active_space: 0,
            displays: Vec::new(),
            spaces: HashMap::new(),
            frames: HashMap::new(),
            apps: HashMap::new(),
            floating: HashSet::new(),
            float_zooms: HashMap::new(),
            spots: HashMap::new(),
            closed: HashSet::new(),
            focused: None,
            shown_border: None,
            border_tracking: false,
            border_press: None,
            shown_overlay: None,
            previous_space: None,
            reported_focus: None,
            focus_moved: None,
            sent: None,
            holding_focus: None,
            frame_checked: None,
            scratch_starting: None,
            scratch_windows: HashMap::new(),
            scratch_spaces: Vec::new(),
            scratch_closing: None,
            scratch_before: None,
            zoomed: None,
            area: Rect::default(),
            mouse_was_down: false,
            drag: Drag::None,
            before_drag: HashMap::new(),
            stack: Vec::new(),
            manageable: HashSet::new(),
            movable: HashSet::new(),
            mouse_modifier: None,
            gesture_was: None,
            clock: 0.0,
            last_cursor: None,
            under: None,
            hover: None,
            seen: HashSet::new(),
            synced: false,
            refused: HashMap::new(),
            oversized: HashMap::new(),
            fit_back: Vec::new(),
            dock_stuck: false,
            by_hand: false,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// `cberry ...` command lines from keyboard shortcuts.
    pub fn hotkey_commands(&mut self) -> Vec<String> {
        self.backend.hotkey_commands()
    }

    /// Whether the backend wants another look soon without an event: see
    /// [`Backend::wants_another_look`].
    pub fn wants_another_look(&mut self) -> bool {
        // A window bigger than its slot: is it on its way, or refusing it?
        self.backend.wants_another_look() || !self.oversized.is_empty()
    }

    pub fn tree(&self) -> &BspTree {
        &self.tree
    }

    /// The layout of a Space that is not on screen, if it has one.
    pub fn space_tree(&self, space: u64) -> Option<&BspTree> {
        if space == self.active_space {
            Some(&self.tree)
        } else {
            self.spaces.get(&space).map(|s| &s.tree)
        }
    }

    pub fn active_space(&self) -> u64 {
        self.active_space
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// How long an animation frame lasts: one refresh of the display (120
    /// frames a second on ProMotion, 60 elsewhere; 120 if unknown).
    pub fn frame_interval(&mut self) -> std::time::Duration {
        let rate = self
            .backend
            .frame_rate()
            .unwrap_or(120.0)
            .clamp(30.0, 240.0);
        std::time::Duration::from_secs_f64(1.0 / rate)
    }

    pub fn is_animating(&self) -> bool {
        !self.mover.at_rest()
    }

    /// Whether something moves by the user's hand: frames must not wait.
    pub fn is_held(&self) -> bool {
        self.border_tracking
    }

    /// Waits for the next frame of a motion. `remaining` is what is left of
    /// this one by the clock.
    pub fn wait_frame(&mut self, remaining: std::time::Duration) {
        let refresh = self.frame_interval();
        self.backend.wait_frame(remaining, refresh);
    }

    /// Nothing is moving any more.
    pub fn stop_frames(&mut self) {
        self.backend.stop_frames();
    }

    /// The main loop went round once: see [`Backend::end_turn`].
    pub fn end_turn(&mut self) {
        self.backend.end_turn();
    }

    /// Applies new settings. Windows of apps that became floating leave the
    /// layout right away; those that may be tiled again join at the next poll.
    pub fn set_config(&mut self, config: Config) {
        if let Some(level) = config.log_level {
            log::set_max_level(level);
        }
        self.mover.set_duration(config.animation_duration);
        if config.hotkeys != self.config.hotkeys {
            self.backend.set_hotkeys(&config.hotkeys.join("\n"));
        }
        self.config = config;
        let floats = |apps: &HashMap<WinId, String>, config: &Config, id: &WinId| {
            let app = apps.get(id).map_or("", String::as_str);
            config.float_apps.iter().any(|a| app_matches(a, app))
        };
        for id in self.tree.windows() {
            if floats(&self.apps, &self.config, &id) {
                self.tree.remove(id);
                self.mover.halt(id);
                if self.focused == Some(id) {
                    self.focused = self.tree.windows().last().copied();
                }
            }
        }
        for space in self.spaces.values_mut() {
            for id in space.tree.windows() {
                if floats(&self.apps, &self.config, &id) {
                    space.tree.remove(id);
                    if space.focused == Some(id) {
                        space.focused = space.tree.windows().last().copied();
                    }
                }
            }
        }
        self.relayout();
    }

    /// Syncs with the window system: picks up opened and closed windows,
    /// Space switches and display changes. Call this periodically.
    pub fn refresh(&mut self) {
        self.sync();
    }

    /// Reacts to window events, the only way cberry learns that something
    /// changed. A closed window leaves the layout at once, so its neighbours
    /// fill the gap (animated, or instantly with `animation 0`). Returns
    /// whether the window list should be read again now.
    pub fn handle_events(&mut self) -> bool {
        let mut refresh = false;
        let mut dirty = false;
        for event in self.backend.take_events() {
            match event {
                WindowEvent::Destroyed(id) => {
                    self.closed.insert(id);
                    self.floating.remove(&id);
                    if let Some((space, _)) = self.all_tiled().into_iter().find(|(_, w)| *w == id) {
                        debug!("window {id} closed");
                        self.remove_from_space(space, id);
                        dirty |= self.shown_spaces().contains(&space);
                        if self.focused == Some(id) {
                            self.focused = self.tree.windows().last().copied();
                        }
                    }
                    if self.drag != Drag::None {
                        self.drag = Drag::Other;
                        self.set_overlay(None);
                    }
                }
                WindowEvent::Changed => {
                    debug!("event: something changed");
                    refresh = true;
                }
                // While cberry animates, the moves are mostly its own: one
                // look once the animation ends covers them. While the mouse
                // is down, the user is dragging: the release takes a look.
                WindowEvent::Moved(_) => {
                    refresh |= self.mover.at_rest() && !self.backend.mouse_down();
                }
            }
        }
        if dirty {
            self.relayout();
        }
        refresh
    }

    /// Advances animations by `dt` seconds and pushes the new frames.
    pub fn tick(&mut self, dt: f64) {
        self.clock += dt;
        let mut moves = self.mover.advance(dt);
        // Windows making room go first: a window that grows into the space
        // a neighbour has not left yet would cover it for a frame.
        moves.sort_by_key(|(id, frame)| {
            self.frames
                .get(id)
                .is_some_and(|prev| frame.w > prev.w || frame.h > prev.h)
        });
        for (id, frame) in moves {
            // The last frame takes the safe order; it is the one that stays.
            let more = self.mover.in_motion(id);
            match self.frames.insert(id, frame) {
                Some(prev) if more => self.backend.animate_frame(id, frame, prev),
                Some(prev) => self.backend.update_frame(id, frame, prev),
                None => self.backend.set_frame(id, frame),
            }
        }
    }
}

/// `text` as a JSON string.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The zoomed window of a layout and the area it covers.
fn zoom_rect(
    tree: &BspTree,
    zoomed: Option<(WinId, Zoom)>,
    area: Rect,
    gap: i32,
) -> Option<(WinId, Rect)> {
    let (win, zoom) = zoomed?;
    let rect = match zoom {
        Zoom::Fullscreen => tree.contains(win).then_some(area)?,
        Zoom::Parent => tree.parent_rect(win, area, gap)?,
    };
    Some((win, rect))
}

#[cfg(test)]
#[path = "tests/manager.rs"]
pub(crate) mod tests;

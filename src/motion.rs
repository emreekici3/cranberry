//! Window motion.
//!
//! A window is four edges, not a position and a size. Each edge goes from
//! where it was to its goal along macOS's own timing curve (Core Animation's
//! default, the cubic Bézier `0.25, 0.1, 0.25, 1`): a short soft start, most
//! of the way early, and a long gentle landing.
//!
//! * The curve is a function of the time gone by, so the path does not
//!   depend on the frame rate.
//! * It never overshoots. Sent somewhere new in flight, a window heads there
//!   from where it is, on a new curve.
//!
//! Edges are also what makes the rounding to whole points clean. Rounding
//! `x` and `w` apart lets a still edge wobble by a point; here a still edge
//! is the exact number it started as, and a window only moving keeps its
//! exact size, so it is never asked to lay itself out again.

use std::collections::HashMap;

use crate::bsp::WinId;
use crate::geometry::Rect;

/// Largest step a single frame may take, in seconds. A late frame still
/// covers the time that went by; only a real stall is cut short.
const MAX_STEP: f64 = 0.05;
/// Core Animation's default timing curve: control points of a cubic Bézier
/// from `(0, 0)` to `(1, 1)`.
const CURVE: (f64, f64, f64, f64) = (0.25, 0.1, 0.25, 1.0);
/// How far a frame's time may be from a whole number of refreshes and still
/// count as exactly that many, as a share of a refresh.
const PACE_TOLERANCE: f64 = 0.2;

/// The time a frame stands for. The clock read at each frame wobbles by
/// a fraction of a millisecond; the display shows whole refreshes, so steps
/// taken in whole refreshes come out even.
pub fn paced(dt: f64, refresh: f64) -> f64 {
    if refresh <= 0.0 {
        return dt;
    }
    let frames = (dt / refresh).round().max(1.0);
    let whole = frames * refresh;
    if (dt - whole).abs() <= PACE_TOLERANCE * refresh {
        whole
    } else {
        dt
    }
}

/// How far along the curve (0 to 1) a motion is when `x` (0 to 1) of its
/// time has gone by.
fn eased(x: f64) -> f64 {
    let (x1, y1, x2, y2) = CURVE;
    let bezier = |s: f64, a: f64, b: f64| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    let x = x.clamp(0.0, 1.0);
    // The curve's x grows with s: halve the interval down to the s for x.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if bezier(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier((lo + hi) / 2.0, y1, y2)
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    from: f64,
    pos: f64,
    goal: f64,
}

impl Edge {
    fn at(pos: i32, goal: i32) -> Self {
        let pos = f64::from(pos);
        Self {
            from: pos,
            pos,
            goal: f64::from(goal),
        }
    }

    /// Exactly where it is going, and was all along.
    fn still(&self) -> bool {
        self.from == self.goal && self.pos == self.goal
    }

    /// A new goal, set out for from where it is.
    fn set_goal(&mut self, goal: i32) {
        self.from = self.pos;
        self.goal = f64::from(goal);
    }

    fn put(&mut self, along: f64) {
        self.pos = self.from + (self.goal - self.from) * along;
    }
}

/// Start and length of the span between two edges, in whole points. Length
/// is rounded on its own, so a span that only moves keeps it exactly; then
/// the edge standing still decides where the span goes.
fn span(low: &Edge, high: &Edge) -> (i32, i32) {
    let len = (high.pos - low.pos).round();
    let start = if high.still() && !low.still() {
        high.pos - len
    } else {
        low.pos.round()
    };
    (start as i32, len as i32)
}

#[derive(Clone, Copy, Debug)]
struct Motion {
    left: Edge,
    top: Edge,
    right: Edge,
    bottom: Edge,
    /// Seconds since it set out for `target`.
    elapsed: f64,
    target: Rect,
    shown: Rect,
}

impl Motion {
    fn new(from: Rect, to: Rect) -> Self {
        Self {
            left: Edge::at(from.x, to.x),
            top: Edge::at(from.y, to.y),
            right: Edge::at(from.max_x(), to.max_x()),
            bottom: Edge::at(from.max_y(), to.max_y()),
            elapsed: 0.0,
            target: to,
            shown: from,
        }
    }

    fn edges(&mut self) -> [&mut Edge; 4] {
        [
            &mut self.left,
            &mut self.top,
            &mut self.right,
            &mut self.bottom,
        ]
    }

    fn aim(&mut self, to: Rect) {
        if to == self.target {
            return;
        }
        self.target = to;
        self.elapsed = 0.0;
        self.left.set_goal(to.x);
        self.top.set_goal(to.y);
        self.right.set_goal(to.max_x());
        self.bottom.set_goal(to.max_y());
    }

    /// Advances `t` seconds of a motion `duration` long. Returns whether it
    /// is done.
    fn advance(&mut self, t: f64, duration: f64) -> bool {
        self.elapsed += t;
        let along = eased(self.elapsed / duration);
        for edge in self.edges() {
            edge.put(along);
        }
        self.elapsed >= duration
    }

    fn frame(&self) -> Rect {
        let (x, w) = span(&self.left, &self.right);
        let (y, h) = span(&self.top, &self.bottom);
        Rect::new(x, y, w, h)
    }
}

/// Drives every window toward where it was sent.
#[derive(Debug)]
pub struct Mover {
    /// Seconds a motion takes; `0` makes moves instant.
    duration: f64,
    motions: HashMap<WinId, Motion>,
}

impl Mover {
    pub fn new(duration: f64) -> Self {
        Self {
            duration,
            motions: HashMap::new(),
        }
    }

    pub fn set_duration(&mut self, duration: f64) {
        self.duration = duration;
    }

    /// Sends window `id` to `target`. `current` is where it is now, unless
    /// it is in motion: then it carries on from where the motion has it.
    ///
    /// Returns the frame to apply at once when motion is off.
    pub fn send(&mut self, id: WinId, current: Rect, target: Rect) -> Option<Rect> {
        if self.duration <= 0.0 {
            self.motions.remove(&id);
            return (current != target).then_some(target);
        }
        if let Some(motion) = self.motions.get_mut(&id) {
            motion.aim(target);
        } else if current != target {
            self.motions.insert(id, Motion::new(current, target));
        }
        None
    }

    /// Stops window `id` where it is.
    pub fn halt(&mut self, id: WinId) {
        self.motions.remove(&id);
    }

    pub fn at_rest(&self) -> bool {
        self.motions.is_empty()
    }

    pub fn in_motion(&self, id: WinId) -> bool {
        self.motions.contains_key(&id)
    }

    /// Where `id` is going, if it is in motion.
    pub fn heading(&self, id: WinId) -> Option<Rect> {
        self.motions.get(&id).map(|m| m.target)
    }

    /// Advances everything by `dt` seconds. Returns the frames that changed.
    pub fn advance(&mut self, dt: f64) -> Vec<(WinId, Rect)> {
        let t = dt.clamp(0.0, MAX_STEP);
        let duration = self.duration.max(f64::EPSILON);
        let mut changed = Vec::with_capacity(self.motions.len());
        self.motions.retain(|&id, motion| {
            let done = motion.advance(t, duration);
            let frame = if done { motion.target } else { motion.frame() };
            // The last frame goes out even if rounding got there sooner: it
            // is the one a window is told it stays at.
            if frame != motion.shown || done {
                motion.shown = frame;
                changed.push((id, frame));
            }
            !done
        });
        changed
    }
}

#[cfg(test)]
#[path = "tests/motion.rs"]
mod tests;

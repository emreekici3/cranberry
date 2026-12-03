//! Basic integer geometry in screen points (macOS global coordinates:
//! origin at the top-left of the main display, y grows downwards).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// The part of this rect a grid cell covers: `[rows, cols, x, y, w, h]`.
    /// Edges are rounded so neighbouring cells meet.
    pub fn grid_cell(&self, [rows, cols, x, y, w, h]: [u32; 6]) -> Rect {
        let cols = cols.max(1) as i64;
        let rows = rows.max(1) as i64;
        let col = |i: u32| self.x + (self.w as i64 * i as i64 / cols) as i32;
        let row = |i: u32| self.y + (self.h as i64 * i as i64 / rows) as i32;
        let (x0, y0) = (col(x), row(y));
        Rect::new(x0, y0, col(x + w) - x0, row(y + h) - y0)
    }

    /// Where a `w` x `h` window goes in `cell` (a part of `self`) when it
    /// cannot take the cell's size: against each edge of `self` the cell
    /// touches, centred in the cell along the others, and kept inside `self`.
    pub fn align_in(&self, cell: Rect, w: i32, h: i32) -> Rect {
        let along = |start: i32, size: i32, len: i32, lo: i32, hi: i32| {
            let (at_start, at_end) = (start <= lo, start + size >= hi);
            let pos = match (at_start, at_end) {
                (true, false) => start,
                (false, true) => start + size - len,
                _ => start + (size - len) / 2,
            };
            pos.min(hi - len).max(lo)
        };
        Rect::new(
            along(cell.x, cell.w, w, self.x, self.max_x()),
            along(cell.y, cell.h, h, self.y, self.max_y()),
            w,
            h,
        )
    }

    /// The edge of this rect nearest to a point inside it, relative to its
    /// size (so a tall window's top and bottom count as much as its sides).
    pub fn nearest_side(&self, x: f32, y: f32) -> Direction {
        let (cx, cy) = self.center();
        let dx = (x - cx) / self.w.max(1) as f32;
        let dy = (y - cy) / self.h.max(1) as f32;
        if dx.abs() >= dy.abs() {
            if dx < 0.0 {
                Direction::Left
            } else {
                Direction::Right
            }
        } else if dy < 0.0 {
            Direction::Up
        } else {
            Direction::Down
        }
    }

    /// The half of this rect on `side`.
    pub fn half(&self, side: Direction) -> Rect {
        let (hw, hh) = (self.w / 2, self.h / 2);
        match side {
            Direction::Left => Rect::new(self.x, self.y, hw, self.h),
            Direction::Right => Rect::new(self.x + hw, self.y, self.w - hw, self.h),
            Direction::Up => Rect::new(self.x, self.y, self.w, hh),
            Direction::Down => Rect::new(self.x, self.y + hh, self.w, self.h - hh),
        }
    }

    pub const fn max_x(&self) -> i32 {
        self.x + self.w
    }

    pub const fn max_y(&self) -> i32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (
            self.x as f32 + self.w as f32 / 2.0,
            self.y as f32 + self.h as f32 / 2.0,
        )
    }

    /// Shrinks the rect by the given insets. Never returns a negative size.
    pub fn inset(&self, p: &Padding) -> Rect {
        Rect {
            x: self.x + p.left,
            y: self.y + p.top,
            w: (self.w - p.left - p.right).max(1),
            h: (self.h - p.top - p.bottom).max(1),
        }
    }

    /// Whether the two rects overlap (touching edges do not count).
    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.max_x()
            && other.x < self.max_x()
            && self.y < other.max_y()
            && other.y < self.max_y()
    }

    pub fn contains_point(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32
            && x < self.max_x() as f32
            && y >= self.y as f32
            && y < self.max_y() as f32
    }
}

/// Edge insets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Padding {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

impl Padding {
    pub const fn uniform(v: i32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
}

/// A cardinal direction, used by focus/swap/resize commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "left" | "west" | "h" => Some(Self::Left),
            "right" | "east" | "l" => Some(Self::Right),
            "up" | "north" | "k" => Some(Self::Up),
            "down" | "south" | "j" => Some(Self::Down),
            _ => None,
        }
    }
}

/// The screen edge the Dock is attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockEdge {
    Bottom,
    Left,
    Right,
}

/// A Dock that is shown (not set to hide itself): its edge, and how many
/// points of that edge it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dock {
    pub edge: DockEdge,
    pub thickness: i32,
}

/// The area windows may use on a display: below the menu bar, whose bottom
/// is taken from `visible` (the system's visible frame), and clear of `dock`.
/// With `dock` set to `None` (it hides itself, or sits on another display)
/// windows reach the display's other three edges.
pub fn usable_area(display: Rect, visible: Rect, dock: Option<Dock>) -> Rect {
    let top = visible.y.clamp(display.y, display.max_y() - 1);
    let mut r = Rect::new(display.x, top, display.w, display.max_y() - top);
    if let Some(d) = dock {
        let t = d.thickness.clamp(0, r.w.min(r.h) / 2);
        match d.edge {
            DockEdge::Bottom => r.h -= t,
            DockEdge::Left => {
                r.x += t;
                r.w -= t;
            }
            DockEdge::Right => r.w -= t,
        }
    }
    r
}

/// Room macOS may keep at a display's edge for a Dock that hides itself, in
/// points: the sliver it leaves to show the Dock again.
const HIDDEN_DOCK_ROOM: i32 = 20;

/// Whether `visible` (the system's visible frame) keeps room for a Dock at
/// the bottom, left or right of `display`. With the Dock set to hide itself
/// it should not: macOS 27 sometimes does all the same.
pub fn keeps_dock_room(display: Rect, visible: Rect) -> bool {
    display.max_y() - visible.max_y() > HIDDEN_DOCK_ROOM
        || visible.x - display.x > HIDDEN_DOCK_ROOM
        || display.max_x() - visible.max_x() > HIDDEN_DOCK_ROOM
}

#[cfg(test)]
#[path = "tests/geometry.rs"]
mod tests;

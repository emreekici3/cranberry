//! Binary space partitioning layout.
//!
//! Every leaf holds one window; every inner node splits its area in two,
//! either side by side ([`Split::Columns`]) or stacked ([`Split::Rows`]).
//! A new window always splits an existing leaf along that leaf's longer side,
//! so the screen is carved up into a binary tree of panes.

use crate::geometry::{Direction, Rect};

pub type WinId = u32;

const MIN_RATIO: f32 = 0.05;
const MAX_RATIO: f32 = 0.95;
/// How far windows may overlap and still count as side by side: some cannot
/// quite shrink to their slot.
const CUT_TOLERANCE: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// `a` on the left, `b` on the right.
    Columns,
    /// `a` on top, `b` below.
    Rows,
}

impl Split {
    fn toggled(self) -> Self {
        match self {
            Split::Columns => Split::Rows,
            Split::Rows => Split::Columns,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    A,
    B,
}

impl Side {
    fn other(self) -> Self {
        match self {
            Side::A => Side::B,
            Side::B => Side::A,
        }
    }
}

/// Turns one split a quarter clockwise, as `BspTree::rotate` turns them all:
/// side by side becomes stacked with the order kept (left to the top), and
/// stacked becomes side by side with the order reversed (top to the right).
/// Returns whether the two halves change sides.
fn rotate_split(split: &mut Split, ratio: &mut f32) -> bool {
    *split = split.toggled();
    let swapped = *split == Split::Columns;
    if swapped {
        *ratio = 1.0 - *ratio;
    }
    swapped
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Leaf(WinId),
    Split {
        split: Split,
        /// Share of the area given to `a`, in `MIN_RATIO..=MAX_RATIO`.
        ratio: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}

impl Node {
    fn leaf_count(&self) -> usize {
        match self {
            Node::Leaf(_) => 1,
            Node::Split { a, b, .. } => a.leaf_count() + b.leaf_count(),
        }
    }

    fn collect(&self, out: &mut Vec<WinId>) {
        match self {
            Node::Leaf(w) => out.push(*w),
            Node::Split { a, b, .. } => {
                a.collect(out);
                b.collect(out);
            }
        }
    }

    fn path_to(&self, win: WinId, path: &mut Vec<Side>) -> bool {
        match self {
            Node::Leaf(w) => *w == win,
            Node::Split { a, b, .. } => {
                path.push(Side::A);
                if a.path_to(win, path) {
                    return true;
                }
                *path.last_mut().unwrap() = Side::B;
                if b.path_to(win, path) {
                    return true;
                }
                path.pop();
                false
            }
        }
    }
}

/// Where a moved border is, seen from a node next to it: at its start (left
/// or top) or at its end (right or bottom).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Start,
    End,
}

/// The width (`Columns`) or height (`Rows`) of `r`.
fn extent(r: Rect, split: Split) -> i32 {
    match split {
        Split::Columns => r.w,
        Split::Rows => r.h,
    }
}

/// Re-splits `node` (now in `area`, before in `old_area`, the moved border
/// at its `edge`) so that its windows away from the border keep their size:
/// see `BspTree::keep_far_sizes`.
fn absorb(
    node: &mut Node,
    old: &Node,
    area: Rect,
    old_area: Rect,
    border: Split,
    edge: Edge,
    gap: i32,
) {
    let (
        Node::Split { split, ratio, a, b },
        Node::Split {
            ratio: old_ratio,
            a: old_a,
            b: old_b,
            ..
        },
    ) = (node, old)
    else {
        return;
    };
    let (old_ra, old_rb) = split_rect(old_area, *split, *old_ratio, gap);
    if *split == border {
        // The half away from the border keeps its size.
        let avail = (extent(area, border) - gap).max(2);
        let first = match edge {
            Edge::End => extent(old_ra, border),
            Edge::Start => avail - extent(old_rb, border),
        };
        *ratio = (first as f32 / avail as f32).clamp(MIN_RATIO, MAX_RATIO);
        let (ra, rb) = split_rect(area, *split, *ratio, gap);
        match edge {
            Edge::End => absorb(b, old_b, rb, old_rb, border, edge, gap),
            Edge::Start => absorb(a, old_a, ra, old_ra, border, edge, gap),
        }
    } else {
        // Both halves are against the border.
        let (ra, rb) = split_rect(area, *split, *ratio, gap);
        absorb(a, old_a, ra, old_ra, border, edge, gap);
        absorb(b, old_b, rb, old_rb, border, edge, gap);
    }
}

/// The first place the windows part into two groups along one axis: how many
/// lie before it, and where the first group ends and the second starts.
fn cut(windows: &mut [(WinId, Rect)], split: Split) -> Option<(usize, i32, i32)> {
    let span = |r: &Rect| match split {
        Split::Columns => (r.x, r.x + r.w),
        Split::Rows => (r.y, r.y + r.h),
    };
    windows.sort_by_key(|(_, r)| span(r));
    let mut end = i32::MIN;
    for i in 1..windows.len() {
        end = end.max(span(&windows[i - 1].1).1);
        let start = span(&windows[i].1).0;
        if end <= start + CUT_TOLERANCE {
            return Some((i, end, start));
        }
    }
    None
}

/// The tree that lays `windows` out in `area` as they are now, if one does.
fn carve(windows: &mut [(WinId, Rect)], area: Rect, gap: i32) -> Option<Node> {
    if let [(id, _)] = windows {
        return Some(Node::Leaf(*id));
    }
    let (split, (at, end, start)) = cut(windows, Split::Columns)
        .map(|c| (Split::Columns, c))
        .or_else(|| cut(windows, Split::Rows).map(|c| (Split::Rows, c)))?;
    let (origin, size) = match split {
        Split::Columns => (area.x, area.w),
        Split::Rows => (area.y, area.h),
    };
    let first = (end + start - gap) as f32 / 2.0 - origin as f32;
    let ratio = (first / (size - gap).max(1) as f32).clamp(MIN_RATIO, MAX_RATIO);
    let (rect_a, rect_b) = split_rect(area, split, ratio, gap);
    let (before, after) = windows.split_at_mut(at);
    Some(Node::Split {
        split,
        ratio,
        a: Box::new(carve(before, rect_a, gap)?),
        b: Box::new(carve(after, rect_b, gap)?),
    })
}

/// Splits `area` into the two child areas of a split node, leaving `gap`
/// points between them.
pub fn split_rect(area: Rect, split: Split, ratio: f32, gap: i32) -> (Rect, Rect) {
    match split {
        Split::Columns => {
            let avail = (area.w - gap).max(2);
            let aw = ((avail as f32) * ratio).round() as i32;
            let aw = aw.clamp(1, avail - 1);
            (
                Rect::new(area.x, area.y, aw, area.h),
                Rect::new(area.x + aw + gap, area.y, avail - aw, area.h),
            )
        }
        Split::Rows => {
            let avail = (area.h - gap).max(2);
            let ah = ((avail as f32) * ratio).round() as i32;
            let ah = ah.clamp(1, avail - 1);
            (
                Rect::new(area.x, area.y, area.w, ah),
                Rect::new(area.x, area.y + ah + gap, area.w, avail - ah),
            )
        }
    }
}

/// Where a window sat in a tree: each step down from the root to it, with
/// how the area was split there. A window can go back to the same place in
/// that tree, or to the same place in another.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot(Vec<(Side, Split, f32)>);

/// A split in a tree, by the way down to it from the root.
#[derive(Clone, Debug, PartialEq)]
pub struct At(Vec<Side>);

/// A change to the shape of a tree that a spot taken from it should follow,
/// so the window still goes back where the change would have put it.
#[derive(Clone, Debug, PartialEq)]
pub enum Reshape {
    Rotate,
    Flip(At),
    ToggleSplit(At),
}

impl Spot {
    /// Applies `change` to the place, as it was applied to the tree the
    /// spot came from (now without the window).
    pub fn reshape(&mut self, change: &Reshape) {
        let at = match change {
            Reshape::Rotate => {
                for (side, split, ratio) in &mut self.0 {
                    if rotate_split(split, ratio) {
                        *side = side.other();
                    }
                }
                return;
            }
            Reshape::Flip(at) | Reshape::ToggleSplit(at) => at,
        };
        // Only a split on the way down to the window's place counts: the
        // last step is the split the window made, which is not in the tree,
        // and a split under it is inside what the window shared its slot with.
        let depth = at.0.len();
        let on_the_way = depth + 1 < self.0.len()
            && self.0.iter().zip(&at.0).all(|((side, _, _), s)| side == s);
        if !on_the_way {
            return;
        }
        let (side, split, ratio) = &mut self.0[depth];
        match change {
            Reshape::Flip(_) => {
                *side = side.other();
                *ratio = 1.0 - *ratio;
            }
            _ => *split = split.toggled(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BspTree {
    root: Option<Node>,
}

impl BspTree {
    pub fn new() -> Self {
        Self::default()
    }

    /// The tree of windows already laid out without overlaps, or `None` if
    /// nothing like a tree would keep them where they are.
    pub fn from_frames(windows: &[(WinId, Rect)], area: Rect, gap: i32) -> Option<Self> {
        if windows.is_empty() {
            return None;
        }
        let mut windows = windows.to_vec();
        Some(Self {
            root: Some(carve(&mut windows, area, gap)?),
        })
    }

    pub fn root(&self) -> Option<&Node> {
        self.root.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub fn len(&self) -> usize {
        self.root.as_ref().map_or(0, Node::leaf_count)
    }

    pub fn contains(&self, win: WinId) -> bool {
        self.path(win).is_some()
    }

    /// Windows in tree order (left/top first).
    pub fn windows(&self) -> Vec<WinId> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.collect(&mut out);
        }
        out
    }

    /// The tree part of the way from `self` to `to`, which must have the
    /// same windows in the same splits: every ratio `t` of the way (0 is
    /// `self`, 1 is `to`). `None` if the two trees differ otherwise.
    pub fn interpolate(&self, to: &BspTree, t: f32) -> Option<BspTree> {
        fn rec(a: &Node, b: &Node, t: f32) -> Option<Node> {
            match (a, b) {
                (Node::Leaf(x), Node::Leaf(y)) if x == y => Some(Node::Leaf(*x)),
                (
                    Node::Split {
                        split: s1,
                        ratio: r1,
                        a: a1,
                        b: b1,
                    },
                    Node::Split {
                        split: s2,
                        ratio: r2,
                        a: a2,
                        b: b2,
                    },
                ) if s1 == s2 => Some(Node::Split {
                    split: *s1,
                    ratio: r1 + (r2 - r1) * t,
                    a: Box::new(rec(a1, a2, t)?),
                    b: Box::new(rec(b1, b2, t)?),
                }),
                _ => None,
            }
        }
        match (&self.root, &to.root) {
            (Some(a), Some(b)) => Some(BspTree {
                root: Some(rec(a, b, t)?),
            }),
            (None, None) => Some(BspTree::new()),
            _ => None,
        }
    }

    /// Computes the frame of every window inside `area`: each split gives
    /// its first half its ratio of the room, whatever the windows in it
    /// would rather have.
    pub fn layout(&self, area: Rect, gap: i32) -> Vec<(WinId, Rect)> {
        fn rec(node: &Node, area: Rect, gap: i32, out: &mut Vec<(WinId, Rect)>) {
            match node {
                Node::Leaf(w) => out.push((*w, area)),
                Node::Split { split, ratio, a, b } => {
                    let (ra, rb) = split_rect(area, *split, *ratio, gap);
                    rec(a, ra, gap, out);
                    rec(b, rb, gap, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            rec(root, area, gap, &mut out);
        }
        out
    }

    /// Inserts `new` by splitting the leaf of `target` (or the last window
    /// when `target` is `None` or unknown). The split follows the longer side
    /// of the target's current frame; the new window takes the right/bottom half.
    /// Returns `false` if the window is already managed.
    pub fn insert(
        &mut self,
        new: WinId,
        target: Option<WinId>,
        area: Rect,
        gap: i32,
        ratio: f32,
    ) -> bool {
        if self.contains(new) {
            return false;
        }
        let Some(root) = &self.root else {
            self.root = Some(Node::Leaf(new));
            return true;
        };
        let target = target
            .filter(|t| self.contains(*t))
            .or_else(|| {
                let mut all = Vec::new();
                root.collect(&mut all);
                all.last().copied()
            })
            .expect("non-empty tree has a window");

        let frame = self
            .layout(area, gap)
            .into_iter()
            .find_map(|(w, r)| (w == target).then_some(r))
            .unwrap_or(area);
        let path = self.path(target).expect("target is in the tree");
        // Split the other way from the window's parent, so splits take
        // turns (side by side, then stacked) and no row of three side by
        // side windows forms. A lone window splits along its longer side.
        let mut parent = self.root.as_ref();
        for side in path.iter().take(path.len().saturating_sub(1)) {
            parent = match parent {
                Some(Node::Split { a, b, .. }) => Some(if *side == Side::A { a } else { b }),
                _ => None,
            };
        }
        let split = match parent {
            Some(Node::Split {
                split: Split::Columns,
                ..
            }) if !path.is_empty() => Split::Rows,
            Some(Node::Split {
                split: Split::Rows, ..
            }) if !path.is_empty() => Split::Columns,
            _ if frame.w >= frame.h => Split::Columns,
            _ => Split::Rows,
        };

        let node = self.node_at_mut(&path);
        *node = Node::Split {
            split,
            ratio: ratio.clamp(MIN_RATIO, MAX_RATIO),
            a: Box::new(Node::Leaf(target)),
            b: Box::new(Node::Leaf(new)),
        };
        true
    }

    /// Puts `new` beside `target`, on its `side`: the two share the target's
    /// old slot equally. Returns `false` if `new` is already managed or
    /// `target` is not.
    pub fn insert_at(&mut self, new: WinId, target: WinId, side: Direction) -> bool {
        if new == target || self.contains(new) {
            return false;
        }
        let Some(path) = self.path(target) else {
            return false;
        };
        let split = match side {
            Direction::Left | Direction::Right => Split::Columns,
            Direction::Up | Direction::Down => Split::Rows,
        };
        let (a, b) = match side {
            Direction::Left | Direction::Up => (new, target),
            Direction::Right | Direction::Down => (target, new),
        };
        *self.node_at_mut(&path) = Node::Split {
            split,
            ratio: 0.5,
            a: Box::new(Node::Leaf(a)),
            b: Box::new(Node::Leaf(b)),
        };
        true
    }

    /// Removes a window; its sibling takes over the parent's whole area.
    pub fn remove(&mut self, win: WinId) -> bool {
        fn rec(node: Node, win: WinId) -> (Option<Node>, bool) {
            match node {
                Node::Leaf(w) if w == win => (None, true),
                leaf @ Node::Leaf(_) => (Some(leaf), false),
                Node::Split { split, ratio, a, b } => {
                    let (new_a, removed) = rec(*a, win);
                    if removed {
                        let node = match new_a {
                            Some(a) => Node::Split {
                                split,
                                ratio,
                                a: Box::new(a),
                                b,
                            },
                            None => *b,
                        };
                        return (Some(node), true);
                    }
                    let a = new_a.expect("untouched subtree survives");
                    let (new_b, removed) = rec(*b, win);
                    let node = match new_b {
                        Some(b) => Node::Split {
                            split,
                            ratio,
                            a: Box::new(a),
                            b: Box::new(b),
                        },
                        None => a,
                    };
                    (Some(node), removed)
                }
            }
        }
        let Some(root) = self.root.take() else {
            return false;
        };
        let (root, removed) = rec(root, win);
        self.root = root;
        removed
    }

    /// Where `win` sits, to put it back there later. `None` for a window
    /// alone in its tree: there is no place to remember.
    pub fn spot(&self, win: WinId) -> Option<Spot> {
        let mut node = self.root.as_ref()?;
        let mut steps = Vec::new();
        for side in self.path(win)? {
            let Node::Split { split, ratio, a, b } = node else {
                return None;
            };
            steps.push((side, *split, *ratio));
            node = if side == Side::A { a } else { b };
        }
        (!steps.is_empty()).then_some(Spot(steps))
    }

    /// Puts `new` at `spot`: down the same steps as far as this tree goes,
    /// then splitting what is there the way it was split, `new` on the same
    /// side. In the same tree, that is just where the window was. In another,
    /// splits take turns as in `insert`, so no three windows end up side by
    /// side. Returns `false` if the window is already managed.
    pub fn insert_at_spot(&mut self, new: WinId, spot: &Spot) -> bool {
        if self.contains(new) {
            return false;
        }
        let Some(root) = self.root.as_ref() else {
            self.root = Some(Node::Leaf(new));
            return true;
        };
        // Never empty: `spot` makes none, and `Spot::reshape` keeps the steps.
        let (mut step, before) = spot.0.split_last().expect("a spot has a step");
        // Find the way to where `new` goes first, then make the one change.
        let mut way = Vec::new();
        let mut parent = None;
        let mut node = root;
        let mut steps = before.iter();
        // Down the way there, as far as this tree goes.
        while let Node::Split { split, a, b, .. } = node {
            let Some(s) = steps.next() else {
                break;
            };
            way.push(s.0);
            parent = Some(*split);
            node = if s.0 == Side::A { a } else { b };
        }
        if let Some(s) = steps.next() {
            // This tree ended before the way did: split as that step did.
            step = s;
        }
        // Splitting a split the same way would line three windows up: go on
        // into it instead, on the window's side.
        while let Node::Split { split, a, b, .. } = node {
            if *split != step.1 {
                break;
            }
            way.push(step.0);
            parent = Some(*split);
            node = if step.0 == Side::A { a } else { b };
        }
        let &(side, mut split, ratio) = step;
        if parent == Some(split) {
            split = split.toggled();
        }
        let node = self.node_at_mut(&way);
        let here = std::mem::replace(node, Node::Leaf(new));
        let (a, b) = match side {
            Side::A => (Node::Leaf(new), here),
            Side::B => (here, Node::Leaf(new)),
        };
        *node = Node::Split {
            split,
            ratio,
            a: Box::new(a),
            b: Box::new(b),
        };
        true
    }

    /// Exchanges the positions of two windows.
    pub fn swap(&mut self, x: WinId, y: WinId) -> bool {
        if x == y {
            return false;
        }
        let (Some(px), Some(py)) = (self.path(x), self.path(y)) else {
            return false;
        };
        *self.node_at_mut(&px) = Node::Leaf(y);
        *self.node_at_mut(&py) = Node::Leaf(x);
        true
    }

    /// Puts window `new` where `old` is; `old` leaves the tree.
    pub fn replace(&mut self, old: WinId, new: WinId) -> bool {
        if self.contains(new) {
            return false;
        }
        let Some(path) = self.path(old) else {
            return false;
        };
        *self.node_at_mut(&path) = Node::Leaf(new);
        true
    }

    /// Moves a border of `win` by `delta` (fraction of the parent's size)
    /// in direction `dir`: the arrow says where the border goes. The border
    /// moved is the window's left (or top) one, the nearest if there are
    /// several; a window against the left (top) of the screen has none, and
    /// its right (bottom) border moves. So a window on the right grows with
    /// left and shrinks with right, one on the left the other way round,
    /// and one in between like one on the right.
    ///
    /// Only the windows along the moved border change size: on both sides,
    /// the windows further away keep theirs (see `keep_far_sizes`). `area`
    /// and `gap` are what the tree is laid out in.
    pub fn resize(&mut self, win: WinId, dir: Direction, delta: f32, area: Rect, gap: i32) -> bool {
        let Some(path) = self.path(win) else {
            return false;
        };
        let old = self.clone();
        let wanted = match dir {
            Direction::Left | Direction::Right => Split::Columns,
            Direction::Up | Direction::Down => Split::Rows,
        };
        // The window is the second half of a split whose border is its left
        // (top) one.
        let facing = Side::B;

        let mut facing_depth = None;
        let mut any_depth = None;
        let mut node = self.root.as_ref().unwrap();
        for (depth, side) in path.iter().enumerate() {
            let Node::Split { split, a, b, .. } = node else {
                break;
            };
            if *split == wanted {
                any_depth = Some(depth);
                if *side == facing {
                    facing_depth = Some(depth);
                }
            }
            node = if *side == Side::A { a } else { b };
        }
        let Some(depth) = facing_depth.or(any_depth) else {
            return false;
        };
        let signed = match dir {
            Direction::Right | Direction::Down => delta,
            Direction::Left | Direction::Up => -delta,
        };
        if let Node::Split { ratio, .. } = self.node_at_mut(&path[..depth]) {
            *ratio = (*ratio + signed).clamp(MIN_RATIO, MAX_RATIO);
        } else {
            return false;
        }
        self.keep_far_sizes(&path[..depth], &old, area, gap);
        true
    }

    /// Places the border on the `dir` side of `win` at an absolute screen
    /// coordinate, as when the user drags that edge with the mouse.
    /// `coord` is the far edge of the split's first half: the window's own
    /// right/bottom edge for `Right`/`Down`, or its left/top edge minus the
    /// gap for `Left`/`Up`. Returns `false` if that edge is a screen edge.
    pub fn set_border(
        &mut self,
        win: WinId,
        dir: Direction,
        coord: i32,
        area: Rect,
        gap: i32,
    ) -> bool {
        let Some(path) = self.path(win) else {
            return false;
        };
        let wanted = match dir {
            Direction::Left | Direction::Right => Split::Columns,
            Direction::Up | Direction::Down => Split::Rows,
        };
        let facing = match dir {
            Direction::Right | Direction::Down => Side::A,
            Direction::Left | Direction::Up => Side::B,
        };

        let mut found = None;
        let mut node = self.root.as_ref().unwrap();
        let mut rect = area;
        for (depth, side) in path.iter().enumerate() {
            let Node::Split { split, ratio, a, b } = node else {
                break;
            };
            if *split == wanted && *side == facing {
                found = Some((depth, rect));
            }
            let (ra, rb) = split_rect(rect, *split, *ratio, gap);
            (node, rect) = if *side == Side::A { (a, ra) } else { (b, rb) };
        }
        let Some((depth, r)) = found else {
            return false;
        };
        let new_ratio = match wanted {
            Split::Columns => (coord - r.x) as f32 / (r.w - gap).max(1) as f32,
            Split::Rows => (coord - r.y) as f32 / (r.h - gap).max(1) as f32,
        };
        let old = self.clone();
        if let Node::Split { ratio, .. } = self.node_at_mut(&path[..depth]) {
            *ratio = new_ratio.clamp(MIN_RATIO, MAX_RATIO);
        } else {
            return false;
        }
        self.keep_far_sizes(&path[..depth], &old, area, gap);
        true
    }

    /// After the split at `prefix` moved its border (`old` is the tree from
    /// before), only the windows touching that border change size. On each
    /// side, every split of the same kind keeps the size of its half away
    /// from the border; the half against it takes the change, down to the
    /// windows themselves. (A split the other way has both halves against
    /// the border: both change, as they must.)
    fn keep_far_sizes(&mut self, prefix: &[Side], old: &BspTree, area: Rect, gap: i32) {
        let Some(at) = old.area_at(prefix, area, gap) else {
            return;
        };
        let Some(was) = old.node_at(prefix) else {
            return;
        };
        if let (
            Node::Split { split, ratio, a, b },
            Node::Split {
                ratio: old_ratio,
                a: old_a,
                b: old_b,
                ..
            },
        ) = (self.node_at_mut(prefix), was)
        {
            let (ra, rb) = split_rect(at, *split, *ratio, gap);
            let (old_ra, old_rb) = split_rect(at, *split, *old_ratio, gap);
            absorb(a, old_a, ra, old_ra, *split, Edge::End, gap);
            absorb(b, old_b, rb, old_rb, *split, Edge::Start, gap);
        }
    }

    /// The area of the node at `path`.
    fn area_at(&self, path: &[Side], area: Rect, gap: i32) -> Option<Rect> {
        let mut node = self.root.as_ref()?;
        let mut rect = area;
        for side in path {
            let Node::Split { split, ratio, a, b } = node else {
                return None;
            };
            let (ra, rb) = split_rect(rect, *split, *ratio, gap);
            (node, rect) = if *side == Side::A { (a, ra) } else { (b, rb) };
        }
        Some(rect)
    }

    fn node_at(&self, path: &[Side]) -> Option<&Node> {
        let mut node = self.root.as_ref()?;
        for side in path {
            let Node::Split { a, b, .. } = node else {
                return None;
            };
            node = if *side == Side::A { a } else { b };
        }
        Some(node)
    }

    /// The area of the split that directly contains `win`: what the window
    /// and its sibling share. `None` for a lone window or an unknown one.
    pub fn parent_rect(&self, win: WinId, area: Rect, gap: i32) -> Option<Rect> {
        let path = self.path(win)?;
        let (_, parent) = path.split_last()?;
        let mut node = self.root.as_ref()?;
        let mut rect = area;
        for side in parent {
            let Node::Split { split, ratio, a, b } = node else {
                return None;
            };
            let (ra, rb) = split_rect(rect, *split, *ratio, gap);
            (node, rect) = if *side == Side::A { (a, ra) } else { (b, rb) };
        }
        Some(rect)
    }

    /// The split containing `win`, the one `flip` and `toggle_split` change.
    pub fn split_of(&self, win: WinId) -> Option<At> {
        let mut path = self.path(win)?;
        path.pop()?;
        Some(At(path))
    }

    /// Switches the split containing `win` between columns and rows.
    pub fn toggle_split(&mut self, win: WinId) -> bool {
        self.with_parent(win, |split, _ratio, _a, _b| *split = split.toggled())
    }

    /// Swaps the two halves of the split containing `win`.
    pub fn flip(&mut self, win: WinId) -> bool {
        self.with_parent(win, |_split, ratio, a, b| {
            std::mem::swap(a, b);
            *ratio = 1.0 - *ratio;
        })
    }

    /// Rotates the whole layout by 90° clockwise.
    pub fn rotate(&mut self) {
        fn rec(node: &mut Node) {
            if let Node::Split { split, ratio, a, b } = node {
                if rotate_split(split, ratio) {
                    std::mem::swap(a, b);
                }
                rec(a);
                rec(b);
            }
        }
        if let Some(root) = &mut self.root {
            rec(root);
        }
    }

    /// Sets every split back to `ratio`: the layout the windows had when
    /// they opened, before any resize.
    pub fn equalize(&mut self, ratio: f32) {
        fn rec(node: &mut Node, ratio: f32) {
            if let Node::Split { ratio: r, a, b, .. } = node {
                *r = ratio;
                rec(a, ratio);
                rec(b, ratio);
            }
        }
        if let Some(root) = &mut self.root {
            rec(root, ratio.clamp(MIN_RATIO, MAX_RATIO));
        }
    }

    /// Gives every window the same share of the screen.
    pub fn balance(&mut self) {
        fn rec(node: &mut Node) {
            if let Node::Split { ratio, a, b, .. } = node {
                let (na, nb) = (a.leaf_count() as f32, b.leaf_count() as f32);
                *ratio = na / (na + nb);
                rec(a);
                rec(b);
            }
        }
        if let Some(root) = &mut self.root {
            rec(root);
        }
    }

    fn with_parent(
        &mut self,
        win: WinId,
        f: impl FnOnce(&mut Split, &mut f32, &mut Box<Node>, &mut Box<Node>),
    ) -> bool {
        let Some(path) = self.path(win) else {
            return false;
        };
        let Some((_, parent)) = path.split_last() else {
            return false;
        };
        if let Node::Split { split, ratio, a, b } = self.node_at_mut(parent) {
            f(split, ratio, a, b);
            true
        } else {
            false
        }
    }

    fn path(&self, win: WinId) -> Option<Vec<Side>> {
        let root = self.root.as_ref()?;
        let mut path = Vec::new();
        root.path_to(win, &mut path).then_some(path)
    }

    fn node_at_mut(&mut self, path: &[Side]) -> &mut Node {
        let mut node = self.root.as_mut().expect("path into empty tree");
        for side in path {
            node = match node {
                Node::Split { a, b, .. } => {
                    if *side == Side::A {
                        a
                    } else {
                        b
                    }
                }
                Node::Leaf(_) => unreachable!("path runs past a leaf"),
            };
        }
        node
    }
}

/// Finds the window next to `from` in direction `dir`, using the frames
/// produced by [`BspTree::layout`]. Picks the closest window that overlaps
/// `from` on the perpendicular axis; ties go to the larger overlap.
pub fn neighbor(layout: &[(WinId, Rect)], from: WinId, dir: Direction) -> Option<WinId> {
    const TOL: i32 = 1;
    fn overlap(a0: i32, a1: i32, b0: i32, b1: i32) -> i32 {
        a1.min(b1) - a0.max(b0)
    }
    let f = layout.iter().find(|(w, _)| *w == from)?.1;
    layout
        .iter()
        .filter(|(w, _)| *w != from)
        .filter_map(|(w, r)| {
            let (ahead, dist, ov) = match dir {
                Direction::Right => (
                    r.x >= f.max_x() - TOL,
                    r.x - f.max_x(),
                    overlap(f.y, f.max_y(), r.y, r.max_y()),
                ),
                Direction::Left => (
                    r.max_x() <= f.x + TOL,
                    f.x - r.max_x(),
                    overlap(f.y, f.max_y(), r.y, r.max_y()),
                ),
                Direction::Down => (
                    r.y >= f.max_y() - TOL,
                    r.y - f.max_y(),
                    overlap(f.x, f.max_x(), r.x, r.max_x()),
                ),
                Direction::Up => (
                    r.max_y() <= f.y + TOL,
                    f.y - r.max_y(),
                    overlap(f.x, f.max_x(), r.x, r.max_x()),
                ),
            };
            (ahead && ov > 0).then_some((dist, -ov, *w))
        })
        .min()
        .map(|(_, _, w)| w)
}

#[cfg(test)]
#[path = "tests/bsp_frames.rs"]
mod frames_tests;

#[cfg(test)]
#[path = "tests/bsp.rs"]
mod tests;

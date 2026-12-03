use super::*;

const AREA: Rect = Rect::new(0, 0, 1000, 600);
const GAP: i32 = 10;

fn frame(t: &BspTree, w: WinId) -> Rect {
    t.layout(AREA, GAP)
        .into_iter()
        .find(|(x, _)| *x == w)
        .unwrap()
        .1
}

fn tree(ids: &[WinId]) -> BspTree {
    let mut t = BspTree::new();
    let mut last = None;
    for &id in ids {
        assert!(t.insert(id, last, AREA, GAP, 0.5));
        last = Some(id);
    }
    t
}

#[test]
fn a_window_goes_back_to_its_spot() {
    // 1 on the left, 2 over 3 on the right.
    let mut t = tree(&[1, 2, 3]);
    let before = t.clone();
    let spot = t.spot(3).unwrap();
    t.remove(3);
    assert!(t.insert_at_spot(3, &spot));
    assert_eq!(t, before);
    assert!(!t.insert_at_spot(3, &spot), "already there");
}

#[test]
fn a_spot_carries_over_to_another_tree() {
    let spot = tree(&[1, 2, 3]).spot(3).unwrap();
    // Two windows side by side: 3 goes under the right one.
    let mut two = tree(&[4, 5]);
    assert!(two.insert_at_spot(3, &spot));
    assert_eq!(frame(&two, 4), Rect::new(0, 0, 495, 600));
    assert_eq!(frame(&two, 5), Rect::new(505, 0, 495, 295));
    assert_eq!(frame(&two, 3), Rect::new(505, 305, 495, 295));
    // One window: 3 goes to its right, as far as that tree goes.
    let mut one = tree(&[4]);
    assert!(one.insert_at_spot(3, &spot));
    assert_eq!(frame(&one, 4), Rect::new(0, 0, 495, 600));
    assert_eq!(frame(&one, 3), Rect::new(505, 0, 495, 600));
    // No window: 3 has it all.
    let mut none = BspTree::new();
    assert!(none.insert_at_spot(3, &spot));
    assert_eq!(frame(&none, 3), AREA);
}

/// Trees of two to five windows in many shapes: as they open, turned,
/// and with each split flipped.
fn shapes() -> Vec<BspTree> {
    let mut out = Vec::new();
    for n in 2..=5 {
        let ids: Vec<WinId> = (1..=n).collect();
        let base = tree(&ids);
        let mut turned = base.clone();
        for _ in 0..3 {
            turned.rotate();
            out.push(turned.clone());
        }
        for &w in &ids {
            let mut flipped = base.clone();
            flipped.flip(w);
            out.push(flipped);
        }
        out.push(base);
    }
    out
}

/// `t` without `w`, and the spot `w` had in it.
fn without(t: &BspTree, w: WinId) -> (BspTree, Spot) {
    let spot = t.spot(w).unwrap();
    let mut rest = t.clone();
    assert!(rest.remove(w));
    (rest, spot)
}

#[test]
fn every_window_goes_back_to_its_spot() {
    for t in shapes() {
        for w in t.windows() {
            let (mut rest, spot) = without(&t, w);
            assert!(rest.insert_at_spot(w, &spot));
            assert_eq!(rest, t, "window {w} of {t:?}");
        }
    }
}

#[test]
fn a_spot_follows_the_layout_turning() {
    for t in shapes() {
        for w in t.windows() {
            let (mut rest, mut spot) = without(&t, w);
            let mut whole = t.clone();
            for turns in 1..=4 {
                whole.rotate();
                rest.rotate();
                spot.reshape(&Reshape::Rotate);
                let mut back = rest.clone();
                back.insert_at_spot(w, &spot);
                assert_eq!(back, whole, "window {w}, {turns} turns, of {t:?}");
            }
        }
    }
}

#[test]
fn a_spot_follows_a_flip() {
    for t in shapes() {
        for w in t.windows() {
            let (rest, spot) = without(&t, w);
            // Where `w`'s split was, and the side its sibling took.
            let mut was = t.path(w).unwrap();
            let sibling = was.pop().unwrap().other();
            for x in rest.windows() {
                // A window alone has no split to flip.
                let Some(at) = rest.split_of(x) else {
                    continue;
                };
                // The same split in the tree with `w` still in it: one
                // in what `w` shared its slot with is a level further down.
                let mut same = at.0.clone();
                if same.starts_with(&was) {
                    same.insert(was.len(), sibling);
                }
                let mut whole = t.clone();
                let Node::Split { ratio, a, b, .. } = whole.node_at_mut(&same) else {
                    panic!("not a split");
                };
                std::mem::swap(a, b);
                *ratio = 1.0 - *ratio;

                let (mut back, mut spot) = (rest.clone(), spot.clone());
                back.flip(x);
                spot.reshape(&Reshape::Flip(at));
                back.insert_at_spot(w, &spot);
                assert_eq!(back, whole, "window {w}, {x} flipped, of {t:?}");
            }
        }
    }
}

#[test]
fn a_spot_follows_a_toggled_split_without_lining_three_up() {
    // 1 beside 2 over 3; 3 floats, and 1 and 2 are stacked instead.
    let (mut rest, mut spot) = without(&tree(&[1, 2, 3]), 3);
    let at = rest.split_of(2).unwrap();
    rest.toggle_split(2);
    spot.reshape(&Reshape::ToggleSplit(at));
    rest.insert_at_spot(3, &spot);
    // 3 still shares 2's slot, beside it: not a third row.
    assert_eq!(frame(&rest, 1), Rect::new(0, 0, 1000, 295));
    assert_eq!(frame(&rest, 2), Rect::new(0, 305, 495, 295));
    assert_eq!(frame(&rest, 3), Rect::new(505, 305, 495, 295));
}

#[test]
fn a_spot_never_puts_three_side_by_side() {
    // 2 on the right of 1, going to a tree of two side by side: under
    // the right one, not as a third column.
    let spot = tree(&[1, 2]).spot(2).unwrap();
    let mut two = tree(&[4, 5]);
    assert!(two.insert_at_spot(2, &spot));
    assert_eq!(frame(&two, 4), Rect::new(0, 0, 495, 600));
    assert_eq!(frame(&two, 5), Rect::new(505, 0, 495, 295));
    assert_eq!(frame(&two, 2), Rect::new(505, 305, 495, 295));
    // From the left: over the left one.
    let spot = tree(&[1, 2]).spot(1).unwrap();
    let mut two = tree(&[4, 5]);
    assert!(two.insert_at_spot(1, &spot));
    assert_eq!(frame(&two, 1), Rect::new(0, 0, 495, 295));
    assert_eq!(frame(&two, 4), Rect::new(0, 305, 495, 295));
    assert_eq!(frame(&two, 5), Rect::new(505, 0, 495, 600));
}

#[test]
fn a_window_alone_has_no_spot() {
    assert_eq!(tree(&[1]).spot(1), None);
    assert_eq!(tree(&[1, 2]).spot(9), None);
}

#[test]
fn splits_take_turns_so_no_three_sit_side_by_side() {
    // 1 | 2, then a new window next to the wide 1: stacked under it,
    // not a third column, though 1 is wider than tall.
    let mut t = BspTree::new();
    t.insert(1, None, AREA, GAP, 0.5);
    t.insert(2, Some(1), AREA, GAP, 0.5);
    t.insert(3, Some(1), AREA, GAP, 0.5);
    let layout: std::collections::HashMap<_, _> = t.layout(AREA, GAP).into_iter().collect();
    assert_eq!(layout[&1].x, layout[&3].x);
    assert!(layout[&3].y > layout[&1].y);
    assert!(layout[&2].x > layout[&1].x);
}

#[test]
fn first_window_fills_area() {
    let t = tree(&[1]);
    assert_eq!(t.layout(AREA, GAP), vec![(1, AREA)]);
}

#[test]
fn second_window_splits_longer_side() {
    let t = tree(&[1, 2]);
    assert_eq!(frame(&t, 1), Rect::new(0, 0, 495, 600));
    assert_eq!(frame(&t, 2), Rect::new(505, 0, 495, 600));
}

#[test]
fn third_window_splits_tall_leaf_into_rows() {
    let t = tree(&[1, 2, 3]);
    assert_eq!(frame(&t, 1), Rect::new(0, 0, 495, 600));
    assert_eq!(frame(&t, 2), Rect::new(505, 0, 495, 295));
    assert_eq!(frame(&t, 3), Rect::new(505, 305, 495, 295));
}

#[test]
fn duplicate_insert_is_rejected() {
    let mut t = tree(&[1, 2]);
    assert!(!t.insert(2, None, AREA, GAP, 0.5));
    assert_eq!(t.len(), 2);
}

#[test]
fn remove_promotes_sibling() {
    let mut t = tree(&[1, 2, 3]);
    assert!(t.remove(2));
    assert_eq!(frame(&t, 3), Rect::new(505, 0, 495, 600));
    assert!(t.remove(1));
    assert_eq!(t.layout(AREA, GAP), vec![(3, AREA)]);
    assert!(t.remove(3));
    assert!(t.is_empty());
    assert!(!t.remove(3));
}

#[test]
fn neighbors() {
    let t = tree(&[1, 2, 3]);
    let l = t.layout(AREA, GAP);
    assert_eq!(neighbor(&l, 1, Direction::Right), Some(2));
    assert_eq!(neighbor(&l, 3, Direction::Left), Some(1));
    assert_eq!(neighbor(&l, 2, Direction::Down), Some(3));
    assert_eq!(neighbor(&l, 3, Direction::Up), Some(2));
    assert_eq!(neighbor(&l, 1, Direction::Left), None);
    assert_eq!(neighbor(&l, 1, Direction::Up), None);
}

#[test]
fn swap_exchanges_frames() {
    let mut t = tree(&[1, 2, 3]);
    let (f1, f3) = (frame(&t, 1), frame(&t, 3));
    assert!(t.swap(1, 3));
    assert_eq!(frame(&t, 3), f1);
    assert_eq!(frame(&t, 1), f3);
}

#[test]
fn resize_grows_toward_direction() {
    let mut t = tree(&[1, 2]);
    assert!(t.resize(1, Direction::Right, 0.1, AREA, GAP));
    assert_eq!(frame(&t, 1).w, 594);
    // Window 2 has no right border to move: its left border moves right instead.
    assert!(t.resize(2, Direction::Right, 0.1, AREA, GAP));
    assert_eq!(frame(&t, 1).w, 693);
    // No row split exists.
    assert!(!t.resize(1, Direction::Down, 0.1, AREA, GAP));
}

#[test]
fn resize_picks_nearest_matching_border() {
    let mut t = tree(&[1, 2, 3]);
    // Window 3 sits in the bottom row of the right column: moving up hits the row split.
    assert!(t.resize(3, Direction::Up, 0.1, AREA, GAP));
    assert!(frame(&t, 3).h > 295);
    assert_eq!(frame(&t, 1), Rect::new(0, 0, 495, 600));
}

#[test]
fn set_border_follows_dragged_edge() {
    let mut t = tree(&[1, 2, 3]);
    // Drag window 1's right edge to x = 600.
    assert!(t.set_border(1, Direction::Right, 600, AREA, GAP));
    assert_eq!(frame(&t, 1).max_x(), 600);
    assert_eq!(frame(&t, 2).x, 610);
    // Drag window 3's top edge to y = 200: the border between 2 and 3 moves.
    assert!(t.set_border(3, Direction::Up, 200 - GAP, AREA, GAP));
    assert_eq!(frame(&t, 3).y, 200);
    assert_eq!(frame(&t, 2).max_y(), 190);
    // Window 1's left edge is the screen edge.
    assert!(!t.set_border(1, Direction::Left, 50, AREA, GAP));
}

#[test]
fn ratio_is_clamped() {
    let mut t = tree(&[1, 2]);
    for _ in 0..20 {
        t.resize(1, Direction::Right, 0.2, AREA, GAP);
    }
    assert!(frame(&t, 2).w >= 20);
}

#[test]
fn toggle_split_and_flip() {
    let mut t = tree(&[1, 2]);
    assert!(t.toggle_split(2));
    assert_eq!(frame(&t, 1), Rect::new(0, 0, 1000, 295));
    assert!(t.flip(1));
    assert_eq!(frame(&t, 2), Rect::new(0, 0, 1000, 295));
    let mut single = tree(&[1]);
    assert!(!single.toggle_split(1));
}

#[test]
fn rotate_clockwise() {
    let mut t = tree(&[1, 2]);
    t.rotate();
    assert_eq!(frame(&t, 1).y, 0);
    assert_eq!(frame(&t, 2).y, 305);
    t.rotate();
    // Top window moved to the right.
    assert_eq!(frame(&t, 1).x, 505);
    assert_eq!(frame(&t, 2).x, 0);
    t.rotate();
    t.rotate();
    assert_eq!(t.layout(AREA, GAP), tree(&[1, 2]).layout(AREA, GAP));
}

#[test]
fn equalize_puts_every_border_back_in_the_middle() {
    let fresh = tree(&[1, 2, 3]);
    let mut t = fresh.clone();
    t.resize(3, Direction::Left, 0.2, AREA, GAP);
    t.resize(3, Direction::Up, 0.2, AREA, GAP);
    assert_ne!(t.layout(AREA, GAP), fresh.layout(AREA, GAP));
    t.equalize(0.5);
    assert_eq!(t.layout(AREA, GAP), fresh.layout(AREA, GAP));
}

#[test]
fn balance_equalizes_shares() {
    let mut t = tree(&[1, 2, 3]);
    t.toggle_split(3); // right column becomes two side-by-side windows
    t.balance();
    let widths: Vec<i32> = t.layout(AREA, GAP).iter().map(|(_, r)| r.w).collect();
    let (min, max) = (widths.iter().min().unwrap(), widths.iter().max().unwrap());
    // Off by at most the gap, which the outer split spends on one side.
    assert!(max - min <= GAP, "{widths:?}");
}

#[test]
fn parent_rect_is_the_shared_area() {
    let t = tree(&[1, 2, 3]);
    assert_eq!(t.parent_rect(1, AREA, GAP), Some(AREA));
    // 2 and 3 share the right column.
    assert_eq!(
        t.parent_rect(3, AREA, GAP),
        Some(Rect::new(505, 0, 495, 600))
    );
    assert_eq!(t.parent_rect(9, AREA, GAP), None);
    assert_eq!(tree(&[1]).parent_rect(1, AREA, GAP), None);
}

#[test]
fn windows_in_order() {
    let mut t = tree(&[5, 7, 9]);
    assert_eq!(t.windows(), vec![5, 7, 9]);
    t.swap(5, 9);
    assert_eq!(t.windows(), vec![9, 7, 5]);
}
#[test]
fn interpolates_ratios_between_trees_of_one_shape() {
    let a = tree(&[1, 2, 3]);
    let mut b = a.clone();
    b.resize(1, Direction::Right, 0.2, AREA, GAP);
    let half = a.interpolate(&b, 0.5).unwrap();
    let w = |t: &BspTree| t.layout(AREA, GAP)[0].1.w;
    assert!(w(&a) < w(&half) && w(&half) < w(&b));
    assert_eq!(a.interpolate(&b, 0.0).unwrap(), a);
    let mut other = a.clone();
    other.swap(1, 2);
    assert!(a.interpolate(&other, 0.5).is_none(), "windows moved");
}
#[test]
fn an_arrow_moves_a_border_its_way_left_or_top_border_first() {
    // Three side by side: 1 | 2 | 3.
    let mut three = tree(&[1, 2]);
    three.insert_at(3, 2, Direction::Right);
    let f = |t: &BspTree, w: WinId| {
        t.layout(AREA, GAP)
            .into_iter()
            .find(|(x, _)| *x == w)
            .unwrap()
            .1
    };
    // (window, arrow, grows): the border moved goes the arrow's way.
    for (win, dir, grows) in [
        (1, Direction::Right, true),
        (1, Direction::Left, false),
        (2, Direction::Left, true),
        (2, Direction::Right, false),
        (3, Direction::Left, true),
        (3, Direction::Right, false),
    ] {
        let mut t = three.clone();
        let before = f(&t, win);
        assert!(t.resize(win, dir, 0.1, AREA, GAP));
        let after = f(&t, win);
        assert_eq!(after.w > before.w, grows, "window {win} {dir:?}");
        // The edge that moved went the arrow's way.
        let moved = if after.x != before.x {
            after.x - before.x
        } else {
            after.max_x() - before.max_x()
        };
        match dir {
            Direction::Left => assert!(moved < 0, "window {win} {dir:?}"),
            _ => assert!(moved > 0, "window {win} {dir:?}"),
        }
    }
    // Stacked, the same with up and down: 1 / 2 / 3.
    let mut stack = BspTree::new();
    let tall = Rect::new(0, 0, 600, 1000);
    stack.insert(1, None, tall, GAP, 0.5);
    stack.insert(2, Some(1), tall, GAP, 0.5);
    stack.insert_at(3, 2, Direction::Down);
    let h = |t: &BspTree, w: WinId| {
        t.layout(tall, GAP)
            .into_iter()
            .find(|(x, _)| *x == w)
            .unwrap()
            .1
            .h
    };
    for (win, dir, grows) in [
        (1, Direction::Down, true),
        (2, Direction::Up, true),
        (2, Direction::Down, false),
        (3, Direction::Up, true),
    ] {
        let mut t = stack.clone();
        let before = h(&t, win);
        assert!(t.resize(win, dir, 0.1, tall, GAP));
        assert_eq!(h(&t, win) > before, grows, "window {win} {dir:?}");
    }
}
#[test]
fn only_the_windows_along_a_moved_border_change_size() {
    // 1 | (2 | 3): the middle window's left border is the outer split.
    let mut three = tree(&[1, 2]);
    three.insert_at(3, 2, Direction::Right);
    let w = |t: &BspTree, win: WinId| {
        t.layout(AREA, GAP)
            .into_iter()
            .find(|(x, _)| *x == win)
            .unwrap()
            .1
    };
    // The middle window grows to the left: the right one stays as it is.
    let mut t = three.clone();
    let (one, two, right) = (w(&t, 1), w(&t, 2), w(&t, 3));
    t.resize(2, Direction::Left, 0.1, AREA, GAP);
    assert!(w(&t, 2).w > two.w);
    assert!(w(&t, 1).w < one.w);
    assert_eq!(
        w(&t, 3),
        right,
        "the window away from the border keeps its frame"
    );
    // The left window grows: only the middle one gives way.
    let mut t = three.clone();
    t.resize(1, Direction::Right, 0.1, AREA, GAP);
    assert!(w(&t, 1).w > one.w);
    assert!(w(&t, 2).w < two.w);
    assert_eq!(w(&t, 3), right);
    // Windows stacked against the border both change, as they must:
    // 1 | (2 / 3), window 1 grows.
    let mut t = tree(&[1, 2, 3]);
    let (two, three) = (w(&t, 2), w(&t, 3));
    t.resize(1, Direction::Right, 0.1, AREA, GAP);
    assert!(w(&t, 2).w < two.w && w(&t, 3).w < three.w);
}

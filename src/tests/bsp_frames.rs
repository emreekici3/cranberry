use super::*;

const AREA: Rect = Rect::new(12, 44, 1488, 926);
const GAP: i32 = 8;

fn sized(tree: &BspTree) -> Vec<(WinId, Rect)> {
    let mut out = tree.layout(AREA, GAP);
    out.sort_by_key(|(w, _)| *w);
    out
}

#[test]
fn a_layout_comes_back_from_its_frames() {
    // One on the left, two stacked on the right, not half and half.
    let mut tree = BspTree::new();
    tree.insert(1, None, AREA, GAP, 0.3);
    tree.insert(2, Some(1), AREA, GAP, 0.3);
    tree.insert(3, Some(2), AREA, GAP, 0.7);
    tree.insert(4, Some(1), AREA, GAP, 0.5);
    let frames = sized(&tree);
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3, 1]] {
        let shuffled: Vec<_> = order.iter().map(|i| frames[*i]).collect();
        let back = BspTree::from_frames(&shuffled, AREA, GAP).unwrap();
        assert_eq!(sized(&back), frames);
    }
}

#[test]
fn windows_that_overlap_make_no_tree() {
    let overlapping = [
        (1, Rect::new(100, 100, 400, 400)),
        (2, Rect::new(300, 200, 400, 400)),
    ];
    assert_eq!(BspTree::from_frames(&overlapping, AREA, GAP), None);
    assert_eq!(BspTree::from_frames(&[], AREA, GAP), None);
}

#[test]
fn a_pinwheel_makes_no_tree() {
    let pinwheel = [
        (1, Rect::new(0, 0, 200, 100)),
        (2, Rect::new(200, 0, 100, 200)),
        (3, Rect::new(100, 200, 200, 100)),
        (4, Rect::new(0, 100, 100, 200)),
    ];
    assert_eq!(BspTree::from_frames(&pinwheel, AREA, GAP), None);
}

#[test]
fn a_window_a_little_too_large_still_counts() {
    let frames = [
        (1, Rect::new(12, 44, 750, 926)),
        (2, Rect::new(758, 44, 742, 926)),
    ];
    assert!(BspTree::from_frames(&frames, AREA, GAP).is_some());
}

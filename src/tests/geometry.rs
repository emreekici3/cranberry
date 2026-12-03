use super::*;

const DISPLAY: Rect = Rect::new(0, 0, 1512, 982);
/// Menu bar 33pt, Dock 70pt at the bottom.
const VISIBLE: Rect = Rect::new(0, 33, 1512, 879);

#[test]
fn sides_and_halves() {
    let r = Rect::new(0, 0, 400, 200);
    assert_eq!(r.nearest_side(10.0, 100.0), Direction::Left);
    assert_eq!(r.nearest_side(390.0, 90.0), Direction::Right);
    assert_eq!(r.nearest_side(200.0, 10.0), Direction::Up);
    assert_eq!(r.nearest_side(150.0, 190.0), Direction::Down);
    assert_eq!(r.half(Direction::Left), Rect::new(0, 0, 200, 200));
    assert_eq!(r.half(Direction::Right), Rect::new(200, 0, 200, 200));
    assert_eq!(r.half(Direction::Up), Rect::new(0, 0, 400, 100));
    assert_eq!(r.half(Direction::Down), Rect::new(0, 100, 400, 100));
}

#[test]
fn grid_cells() {
    let area = Rect::new(10, 30, 1000, 600);
    assert_eq!(area.grid_cell([1, 1, 0, 0, 1, 1]), area);
    assert_eq!(
        area.grid_cell([1, 2, 1, 0, 1, 1]),
        Rect::new(510, 30, 500, 600)
    );
    assert_eq!(
        area.grid_cell([4, 4, 3, 0, 1, 1]),
        Rect::new(760, 30, 250, 150)
    );
    // Cells that do not divide evenly still meet without gaps.
    let odd = Rect::new(0, 0, 100, 100);
    let a = odd.grid_cell([1, 3, 0, 0, 1, 1]);
    let b = odd.grid_cell([1, 3, 1, 0, 1, 1]);
    let c = odd.grid_cell([1, 3, 2, 0, 1, 1]);
    assert_eq!((a.max_x(), b.max_x(), c.max_x()), (b.x, c.x, 100));
}

#[test]
fn hidden_dock_frees_the_bottom() {
    assert_eq!(
        usable_area(DISPLAY, VISIBLE, None),
        Rect::new(0, 33, 1512, 949)
    );
}

#[test]
fn shown_dock_is_kept_clear() {
    let bottom = Dock {
        edge: DockEdge::Bottom,
        thickness: 70,
    };
    assert_eq!(
        usable_area(DISPLAY, VISIBLE, Some(bottom)),
        Rect::new(0, 33, 1512, 879)
    );
    let left = Dock {
        edge: DockEdge::Left,
        thickness: 60,
    };
    assert_eq!(
        usable_area(DISPLAY, VISIBLE, Some(left)),
        Rect::new(60, 33, 1452, 949)
    );
    let right = Dock {
        edge: DockEdge::Right,
        thickness: 60,
    };
    assert_eq!(
        usable_area(DISPLAY, VISIBLE, Some(right)),
        Rect::new(0, 33, 1452, 949)
    );
}

#[test]
fn stale_visible_frame_does_not_matter() {
    // A visible frame that still leaves room for a Dock that now hides.
    let stale = Rect::new(0, 33, 1512, 700);
    assert_eq!(usable_area(DISPLAY, stale, None).max_y(), 982);
}

#[test]
fn absurd_dock_is_bounded() {
    let huge = Dock {
        edge: DockEdge::Bottom,
        thickness: 5000,
    };
    assert!(usable_area(DISPLAY, VISIBLE, Some(huge)).h > 0);
}

#[test]
fn room_kept_for_a_hidden_dock_is_noticed() {
    // The Dock hides itself: the visible frame reaches the bottom.
    assert!(!keeps_dock_room(DISPLAY, Rect::new(0, 33, 1512, 949)));
    // What macOS 27 reports when it is stuck: 949 points tall become 844.
    let stuck = Rect::new(0, 33, 1512, 844);
    assert!(keeps_dock_room(DISPLAY, stuck));
    // At the left or right too.
    assert!(keeps_dock_room(DISPLAY, Rect::new(70, 33, 1442, 949)));
    assert!(keeps_dock_room(DISPLAY, Rect::new(0, 33, 1442, 949)));
    // The few points macOS leaves to bring the Dock back are not room.
    assert!(!keeps_dock_room(DISPLAY, Rect::new(0, 33, 1512, 945)));
}

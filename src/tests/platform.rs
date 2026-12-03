use super::*;

/// Room to spare around every frame in these tests.
const BIG: Rect = Rect {
    x: 0,
    y: 0,
    w: 4000,
    h: 4000,
};

#[test]
fn a_still_right_edge_never_draws_back() {
    // The right window of two shrinks as the left one grows into it.
    let prev = Rect::new(600, 0, 400, 500);
    let shrunk = Rect::new(620, 0, 380, 500);
    assert!(position_first(shrunk, prev, BIG));
    // Moved first, it still reaches the old right edge.
    assert!(shrunk.x + prev.w >= prev.max_x());
    // The right window grows to the left.
    let grown = Rect::new(580, 0, 420, 500);
    assert!(!position_first(grown, prev, BIG));
    // Resized first, it still reaches the right edge.
    assert!(prev.x + grown.w >= grown.max_x());
}

#[test]
fn a_still_bottom_edge_never_draws_back() {
    let prev = Rect::new(0, 300, 500, 300);
    assert!(position_first(Rect::new(0, 320, 500, 280), prev, BIG));
    assert!(!position_first(Rect::new(0, 280, 500, 320), prev, BIG));
}

#[test]
fn without_a_still_far_edge_the_screen_edge_rule_holds() {
    let prev = Rect::new(100, 100, 400, 300);
    // Both edges move: growing moves first, shrinking resizes first.
    assert!(position_first(Rect::new(90, 100, 500, 300), prev, BIG));
    assert!(!position_first(Rect::new(110, 100, 300, 300), prev, BIG));
    // Only the far edge moves: a plain resize, either order is the same.
    assert!(position_first(Rect::new(100, 100, 450, 300), prev, BIG));
}

#[test]
fn a_resize_that_the_screen_edge_would_cut_short_moves_first() {
    // Safari against the right edge of a 1512-point screen, growing to
    // the left by 22 points: resized in place it would need 1526.
    let screen = Rect::new(0, 0, 1512, 982);
    let prev = Rect::new(838, 42, 666, 932);
    let grown = Rect::new(816, 42, 688, 932);
    assert!(position_first(grown, prev, screen));
    // A step small enough to fit is still resized first.
    let nudged = Rect::new(832, 42, 672, 932);
    assert!(!position_first(nudged, prev, screen));
    // An unknown display does not hold anything back.
    assert!(!position_first(grown, prev, Rect::default()));
}

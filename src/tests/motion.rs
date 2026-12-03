use super::*;

const FRAME: f64 = 1.0 / 60.0;
const FROM: Rect = Rect::new(0, 0, 100, 100);
const FAR: Rect = Rect::new(1000, 0, 100, 100);

fn run(a: &mut Mover, dt: f64) -> Vec<Rect> {
    let mut frames = Vec::new();
    for _ in 0..100_000 {
        frames.extend(a.advance(dt).into_iter().map(|(_, f)| f));
        if a.at_rest() {
            return frames;
        }
    }
    panic!("it never arrived");
}

fn sent(from: Rect, to: Rect) -> Vec<Rect> {
    let mut a = Mover::new(0.3);
    a.send(1, from, to);
    run(&mut a, FRAME)
}

#[test]
fn it_lands_exactly() {
    let to = Rect::new(500, 40, 800, 600);
    assert_eq!(*sent(FROM, to).last().unwrap(), to);
}

#[test]
fn it_takes_about_its_duration() {
    let n = sent(FROM, FAR).len();
    assert!((17..=19).contains(&n), "{n} frames for 18 at 60 fps");
}

#[test]
fn the_curve_is_core_animations_default() {
    assert!(eased(0.0).abs() < 1e-9);
    assert!((eased(1.0) - 1.0).abs() < 1e-9);
    // Known points of `0.25, 0.1, 0.25, 1`.
    assert!((eased(0.5) - 0.8024).abs() < 0.001, "{}", eased(0.5));
    assert!((eased(0.25) - 0.4094).abs() < 0.001, "{}", eased(0.25));
}

#[test]
fn from_rest_it_never_overshoots_or_turns_back() {
    let xs: Vec<i32> = sent(FROM, FAR).iter().map(|f| f.x).collect();
    assert!(xs.windows(2).all(|p| p[1] >= p[0]), "{xs:?}");
    assert!(xs.iter().all(|x| *x <= 1000), "{xs:?}");
}

#[test]
fn it_starts_softly_goes_most_of_the_way_early_and_lands_gently() {
    let xs: Vec<i32> = sent(FROM, FAR).iter().map(|f| f.x).collect();
    let steps: Vec<i32> = std::iter::once(xs[0])
        .chain(xs.windows(2).map(|p| p[1] - p[0]))
        .collect();
    let peak = *steps.iter().max().unwrap();
    assert!(steps[0] < peak, "{steps:?}");
    assert!(xs[xs.len() / 2] > 750, "{xs:?}");
    assert!(*steps.last().unwrap() <= 3, "{steps:?}");
}

#[test]
fn a_new_goal_in_flight_is_headed_for_from_where_it_is() {
    let mut a = Mover::new(0.3);
    a.send(1, FROM, FAR);
    let mut last = 0;
    for _ in 0..5 {
        last = a.advance(FRAME)[0].1.x;
    }
    a.send(1, FROM, Rect::new(2000, 0, 100, 100));
    assert!(a.advance(FRAME)[0].1.x > last);
    a.send(1, FROM, FROM);
    assert_eq!(*run(&mut a, FRAME).last().unwrap(), FROM);
}

#[test]
fn the_path_does_not_depend_on_the_frame_rate() {
    let at = |fps: f64| {
        let mut a = Mover::new(0.3);
        a.send(1, FROM, FAR);
        let mut x = 0;
        for _ in 0..(0.15 * fps).round() as usize {
            if let Some(f) = a.advance(1.0 / fps).last() {
                x = f.1.x;
            }
        }
        x
    };
    assert!((at(60.0) - at(120.0)).abs() <= 1);
    assert!((at(60.0) - at(240.0)).abs() <= 1);
}

#[test]
fn a_still_edge_never_moves_a_single_point() {
    // Shrinking from the left, growing from the top: right and bottom.
    let from = Rect::new(600, 200, 401, 301);
    let to = Rect::new(733, 77, 268, 424);
    for frame in sent(from, to) {
        assert_eq!(frame.max_x(), from.max_x(), "{frame:?}");
        assert_eq!(frame.max_y(), from.max_y(), "{frame:?}");
    }
    // Growing to the right: the left edge.
    let to = Rect::new(600, 200, 777, 301);
    for frame in sent(from, to) {
        assert_eq!(frame.x, from.x, "{frame:?}");
        assert_eq!(frame.y, from.y, "{frame:?}");
        assert_eq!(frame.h, from.h, "{frame:?}");
    }
}

#[test]
fn a_window_only_moving_never_changes_size() {
    let from = Rect::new(13, 57, 411, 333);
    let to = Rect::new(977, 402, 411, 333);
    for fps in [59.0, 60.0, 120.0, 144.0] {
        let mut a = Mover::new(0.37);
        a.send(1, from, to);
        for frame in run(&mut a, 1.0 / fps) {
            assert_eq!((frame.w, frame.h), (411, 333), "{frame:?}");
        }
    }
}

#[test]
fn a_stall_does_not_make_it_jump() {
    let mut a = Mover::new(0.3);
    a.send(1, FROM, FAR);
    let late = a.advance(5.0)[0].1.x;
    assert!(late < 900, "{late}");
    assert!(!a.at_rest());
}

#[test]
fn nothing_is_sent_twice() {
    let frames = sent(FROM, Rect::new(3, 0, 100, 100));
    let (_, moving) = frames.split_last().unwrap();
    assert!(moving.windows(2).all(|p| p[0] != p[1]), "{frames:?}");
}

#[test]
fn the_last_frame_always_goes_out() {
    let mut a = Mover::new(0.3);
    a.send(1, FROM, FAR);
    let mut last = None;
    while !a.at_rest() {
        last = a.advance(FRAME).pop().or(last);
        if a.at_rest() {
            assert_eq!(last, Some((1, FAR)));
        }
    }
}

#[test]
fn already_there_is_no_motion() {
    let mut a = Mover::new(0.3);
    assert_eq!(a.send(1, FROM, FROM), None);
    assert!(a.at_rest());
}

#[test]
fn duration_zero_goes_at_once() {
    let mut a = Mover::new(0.0);
    assert_eq!(a.send(1, FROM, FAR), Some(FAR));
    assert!(a.at_rest());
    assert_eq!(a.send(1, FAR, FAR), None);
}

#[test]
fn a_shorter_duration_finishes_sooner() {
    let count = |d: f64| {
        let mut a = Mover::new(d);
        a.send(1, FROM, FAR);
        run(&mut a, FRAME).len()
    };
    assert!(count(0.2) < count(0.6));
}

#[test]
fn cancel_leaves_it_where_it_is() {
    let mut a = Mover::new(0.3);
    a.send(1, FROM, FAR);
    a.advance(FRAME);
    a.halt(1);
    assert!(!a.in_motion(1));
    assert_eq!(a.heading(1), None);
    assert!(a.advance(FRAME).is_empty());
}

#[test]
fn windows_move_independently() {
    let mut a = Mover::new(0.3);
    a.send(1, FROM, FAR);
    a.send(2, FAR, FROM);
    assert_eq!(a.advance(FRAME).len(), 2);
    a.halt(1);
    assert!(a.in_motion(2));
}

#[test]
fn frames_snap_to_whole_refreshes() {
    let refresh = 1.0 / 120.0;
    assert_eq!(paced(refresh * 1.1, refresh), refresh);
    assert_eq!(paced(refresh * 0.9, refresh), refresh);
    assert_eq!(paced(refresh * 2.05, refresh), refresh * 2.0);
    // Halfway between two refreshes: the clock knows best.
    assert_eq!(paced(refresh * 2.5, refresh), refresh * 2.5);
    assert_eq!(paced(0.0, refresh), 0.0);
    assert_eq!(paced(0.01, 0.0), 0.01);
}

use super::*;

#[test]
fn modifier_flags() {
    let h = held(FLAG_ALT | DEV_LALT | FLAG_SHIFT | DEV_RSHIFT);
    assert_eq!(h.alt, (true, false));
    assert_eq!(h.shift, (false, true));
    assert_eq!(h.cmd, (false, false));
    assert!(!h.fun);
    // No side given: the left one.
    assert_eq!(held(FLAG_CMD).cmd, (true, false));
    assert!(held(FLAG_FN).fun);
}

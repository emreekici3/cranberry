use super::*;

fn layout() -> HashMap<char, u16> {
    [
        ('h', 0x04),
        ('l', 0x25),
        ('1', 0x12),
        ('-', 0x1B),
        ('ş', 0x29),
    ]
    .into_iter()
    .collect()
}

fn held_alt_left() -> Held {
    Held {
        alt: (true, false),
        ..Held::default()
    }
}

#[test]
fn parses_lines() {
    let b = Binding::parse("shift + alt - left : cberry swap left").unwrap();
    assert_eq!(b.mods.shift, Side::Any);
    assert_eq!(b.mods.alt, Side::Any);
    assert_eq!(b.key, Key::Code(0x7B));
    assert_eq!(b.command, "cberry swap left");
    assert!(!b.passthrough);

    let b = Binding::parse("hyper - 1 : echo one").unwrap();
    assert_eq!(
        (b.mods.cmd, b.mods.alt, b.mods.shift, b.mods.ctrl),
        (Side::Any, Side::Any, Side::Any, Side::Any)
    );
    let b = Binding::parse("lalt - 0x32 -> : echo grave").unwrap();
    assert_eq!(
        (b.mods.alt, b.key.clone(), b.passthrough),
        (Side::Left, Key::Code(0x32), true)
    );
    let b = Binding::parse("f5 : echo five").unwrap();
    assert_eq!((b.mods, b.key), (Mods::default(), Key::Code(0x60)));
    let b = Binding::parse("alt - - : echo minus").unwrap();
    assert_eq!(b.key, Key::Char('-'));
    let b = Binding::parse("cmd - H : x").unwrap();
    assert_eq!(b.key, Key::Char('h'));
    let b = Binding::parse("alt - return : open -na Terminal").unwrap();
    assert_eq!(b.command, "open -na Terminal");
}

#[test]
fn rejects_bad_lines() {
    assert!(Binding::parse("alt - h").is_err());
    assert!(Binding::parse("alt - h :").is_err());
    assert!(
        Binding::parse("super - h : x")
            .unwrap_err()
            .contains("super")
    );
    assert!(
        Binding::parse("alt - nokey : x")
            .unwrap_err()
            .contains("nokey")
    );
    assert!(Binding::parse("- h : x").is_err());
    assert!(
        check("alt - h : a\nalt - : b")
            .unwrap_err()
            .contains("alt - : b")
    );
    assert_eq!(check("alt - h : a\n\nalt - l : b\n"), Ok(2));
}

#[test]
fn matches_presses() {
    let (hk, problems) = Hotkeys::build(
        "alt - h : cberry focus left\n\
             ralt - l : cberry focus right\n\
             alt - left -> : echo through\n\
             alt - ş : echo turkish\n",
        &layout(),
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(hk.count(), 4);

    // Either alt key takes a plain `alt`.
    assert_eq!(
        hk.press(0x04, &held_alt_left()),
        Some((Action::Cberry("focus left".into()), true))
    );
    let right = Held {
        alt: (false, true),
        ..Held::default()
    };
    assert!(hk.press(0x04, &right).is_some());
    // Extra modifiers or none: no match.
    let with_shift = Held {
        shift: (true, false),
        ..held_alt_left()
    };
    assert_eq!(hk.press(0x04, &with_shift), None);
    assert_eq!(hk.press(0x04, &Held::default()), None);
    // `ralt` wants the right one only.
    assert_eq!(hk.press(0x25, &held_alt_left()), None);
    assert!(hk.press(0x25, &right).is_some());
    // Arrows come with fn set; passthrough lets the key through.
    let arrow = Held {
        fun: true,
        ..held_alt_left()
    };
    assert_eq!(
        hk.press(0x7B, &arrow),
        Some((Action::Shell("echo through".into()), false))
    );
    assert!(hk.press(0x29, &held_alt_left()).is_some());
}

#[test]
fn later_shortcut_wins_and_missing_keys_are_reported() {
    let (hk, problems) = Hotkeys::build(
        "alt - h : first\nalt - h : second\nalt - ğ : nowhere\n",
        &layout(),
    );
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("'ğ'"));
    assert_eq!(
        hk.press(0x04, &held_alt_left()),
        Some((Action::Shell("second".into()), true))
    );
}

#[test]
fn cberry_commands_run_inside() {
    assert_eq!(
        action("cberry focus left"),
        Action::Cberry("focus left".into())
    );
    assert_eq!(
        action("~/bin/cberry swap up"),
        Action::Shell("~/bin/cberry swap up".into())
    );
    assert_eq!(
        action("/Users/me/bin/cberry  space 2"),
        Action::Cberry("space 2".into())
    );
    assert_eq!(
        action("cberry restart"),
        Action::Shell("cberry restart".into())
    );
    assert_eq!(
        action("cberry focus left && echo hi"),
        Action::Shell("cberry focus left && echo hi".into())
    );
    assert_eq!(
        action("open -a Safari"),
        Action::Shell("open -a Safari".into())
    );
}

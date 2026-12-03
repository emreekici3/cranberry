use super::*;

#[test]
fn set_and_get() {
    let mut c = Config::default();
    c.set("gap", &["12"]).unwrap();
    assert_eq!(c.get("gap").unwrap(), "12");

    assert_eq!(c.get("animation").unwrap(), "on");
    c.set("animation", &["off"]).unwrap();
    assert_eq!(c.animation_duration, 0.0);
    assert_eq!(c.get("animation").unwrap(), "off");
    c.set("animation", &["on"]).unwrap();
    assert_eq!(c.animation_duration, ANIMATION);

    c.set("padding", &["40", "8", "8", "8"]).unwrap();
    assert_eq!(c.get("padding").unwrap(), "40 8 8 8");
    c.set("padding", &["10", "20"]).unwrap();
    assert_eq!(c.get("padding").unwrap(), "10 20 10 20");
    c.set("padding", &["5"]).unwrap();
    assert_eq!(c.padding, Padding::uniform(5));
}

#[test]
fn rejects_bad_values() {
    let mut c = Config::default();
    assert!(c.set("gap", &[]).is_err());
    assert!(c.set("gap", &["-1"]).is_err());
    assert!(c.set("gap", &["wide"]).is_err());
    assert!(c.set("gap", &["1", "2"]).is_err());
    assert!(c.set("padding", &["1", "2", "3"]).is_err());
    assert!(c.set("split_ratio", &["1.5"]).is_err());
    assert!(c.set("animation", &["0.3"]).is_err(), "on or off only");
    assert!(c.set("colour", &["red"]).is_err());
    assert!(c.get("colour").is_err());
    assert_eq!(c, Config::default(), "failed sets change nothing");
}

#[test]
fn the_curve_and_speed_are_fixed() {
    let mut c = Config::default();
    for key in [
        "animation_duration",
        "animation_speed",
        "animation_easing",
        "easing",
    ] {
        assert!(c.set(key, &["1"]).is_err(), "{key}");
    }
}

#[test]
fn drag_settings() {
    let mut c = Config::default();
    c.set("drag_color", &["#ff8000"]).unwrap();
    assert_eq!(c.get("drag_color").unwrap(), "ff800040");
    c.set("drag_color", &["0x00ff0080"]).unwrap();
    assert_eq!(c.get("drag_color").unwrap(), "00ff0080");
    assert!(c.set("drag_color", &["red"]).is_err());
    assert!(c.set("drag_color", &["12345"]).is_err());
    c.set("drag_swap", &["off"]).unwrap();
    assert!(!c.drag_swap);
    assert!(c.set("drag_swap", &["maybe"]).is_err());
}

#[test]
fn mouse_settings() {
    let mut c = Config::default();
    assert_eq!(c.get("mouse_modifier").unwrap(), "alt");
    c.set("mouse_modifier", &["cmd"]).unwrap();
    assert_eq!(c.mouse_modifier, Some(Modifier::Cmd));
    c.set("mouse_modifier", &["off"]).unwrap();
    assert_eq!(c.mouse_modifier, None);
    assert_eq!(c.get("mouse_modifier").unwrap(), "off");
    assert!(c.set("mouse_modifier", &["hyper"]).is_err());
    assert_eq!(c.get("mouse_insert_modifier").unwrap(), "off");
    c.set("mouse_insert_modifier", &["cmd"]).unwrap();
    assert_eq!(c.mouse_insert_modifier, Some(Modifier::Cmd));
    assert_eq!(c.get("mouse_insert_modifier").unwrap(), "cmd");
    assert!(c.set("mouse_insert_modifier", &["hyper"]).is_err());
    c.set("mouse_action1", &["resize"]).unwrap();
    c.set("mouse_action2", &["move"]).unwrap();
    assert_eq!(c.mouse_action(MouseButton::Left), MouseAction::Resize);
    assert_eq!(c.mouse_action(MouseButton::Right), MouseAction::Move);
    assert!(c.set("mouse_action1", &["swap"]).is_err());
    c.set("mouse_follows_focus", &["on"]).unwrap();
    c.set("focus_follows_mouse", &["on"]).unwrap();
    assert!(c.mouse_follows_focus && c.focus_follows_mouse);
    assert_eq!(c.get("focus_follows_mouse").unwrap(), "on");
    assert!(c.set("focus_follows_mouse", &["sometimes"]).is_err());
}

#[test]
fn labels_and_space_rules() {
    let mut c = Config::default();
    c.set_label(2, "web");
    c.set_label(3, "web"); // moved
    c.set_label(1, "general");
    assert_eq!(c.space_number("web"), Some(3));
    assert_eq!(c.space_number("general"), Some(1));
    assert_eq!(c.space_number("4"), Some(4));
    assert_eq!(c.space_number("0"), None);
    assert_eq!(c.space_number("music"), None);
    c.set_float_space("web", true);
    c.set_float_space("3", false); // the same Space, by number
    assert!(c.float_spaces.is_empty());
    c.set_space_rule("Safari", "web", false);
    c.set_space_rule("Safari", "2", true);
    assert_eq!(c.space_rules, vec![("Safari".into(), "2".into(), true)]);
}

#[test]
fn rules_match_apps_with_invisible_characters_in_their_names() {
    assert!(app_matches("WhatsApp", "\u{200e}WhatsApp"));
    assert!(app_matches("\u{200e}WhatsApp", "WhatsApp"));
    assert!(app_matches(" Safari ", "Safari\u{feff}"));
    assert!(!app_matches("WhatsApp", "WhatsApp Beta"));
    assert!(!app_matches("whatsapp", "WhatsApp"));
    let mut c = Config::default();
    c.set_float_app("WhatsApp", true);
    c.set_float_app("\u{200e}WhatsApp", true);
    assert_eq!(c.float_apps.len(), Config::default().float_apps.len() + 1);
}

#[test]
fn regex_rules() {
    assert!(app_matches("/Webex/", "Cisco Webex Meetings"));
    assert!(app_matches("/Webex/", "Webex"));
    assert!(app_matches("/^Webex$/", "Webex"));
    assert!(!app_matches("/^Webex$/", "Cisco Webex Meetings"));
    assert!(app_matches("/(?i)whatsapp/", "\u{200e}WhatsApp"));
    assert!(app_matches("/^WhatsApp$/", "\u{200e}WhatsApp"));
    assert!(!app_matches("/webex/", "Webex"));
    // A plain name is still matched exactly, even with regex characters.
    assert!(app_matches("Code (Insiders)", "Code (Insiders)"));
    assert!(!app_matches("Code (Insiders)", "Code X"));
    // Only a name between slashes is a pattern.
    assert!(!app_matches("/Webex", "Webex"));
    assert!(app_matches("/Webex", "/Webex"));
}

#[test]
fn bad_regex_rules_are_rejected_and_never_match() {
    assert!(check_app_pattern("/Webex/").is_ok());
    assert!(check_app_pattern("WhatsApp").is_ok());
    assert!(check_app_pattern("(").is_ok());
    assert!(check_app_pattern("/(/").is_err());
    assert!(check_app_pattern("//").is_err());
    assert!(!app_matches("/(/", "("));
}

#[test]
fn a_rule_replaces_only_the_same_pattern() {
    let mut c = Config::default();
    c.set_float_app("/Whats/", true);
    c.set_float_app("WhatsApp", true);
    assert!(c.float_apps.contains(&"/Whats/".to_string()));
    assert!(c.float_apps.contains(&"WhatsApp".to_string()));
    c.set_float_app("/Whats/", false);
    assert!(!c.float_apps.contains(&"/Whats/".to_string()));
    assert!(c.float_apps.contains(&"WhatsApp".to_string()));
    c.set_space_rule("/Webex/", "2", false);
    c.set_space_rule("/Webex/", "3", false);
    assert_eq!(c.space_rules, vec![("/Webex/".into(), "3".into(), false)]);
}

#[test]
fn float_rules() {
    let mut c = Config::default();
    c.set_float_app("Finder", true);
    c.set_float_app("Finder", true);
    assert_eq!(c.float_apps.iter().filter(|a| *a == "Finder").count(), 1);
    c.set_float_app("Calculator", false);
    assert!(!c.float_apps.contains(&"Calculator".to_string()));
}

#[test]
fn every_key_round_trips() {
    let c = Config::default();
    for key in KEYS {
        let value = c.get(key).unwrap();
        let args: Vec<&str> = value.split(' ').collect();
        let mut copy = c.clone();
        copy.set(key, &args).unwrap();
        assert_eq!(copy.get(key).unwrap(), value, "{key}");
    }
}

#[test]
fn a_border_colour_is_opaque_unless_it_says_otherwise() {
    let mut c = Config::default();
    c.set("border_color", &["ffffff"]).unwrap();
    assert_eq!(c.border_color, [1.0, 1.0, 1.0, 1.0]);
    c.set("border_color", &["ffffff80"]).unwrap();
    assert!((c.border_color[3] - 0.502).abs() < 0.01);
}

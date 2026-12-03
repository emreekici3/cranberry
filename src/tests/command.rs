use super::*;

#[test]
fn parses_spaces() {
    assert_eq!(
        Command::parse("label 2 web"),
        Ok(Command::Label(Some((2, "web".into()))))
    );
    assert_eq!(Command::parse("label"), Ok(Command::Label(None)));
    assert!(Command::parse("label 0 web").is_err());
    assert!(Command::parse("label web 2").is_err());
    assert!(Command::parse("label 2 3").is_err());
    assert!(Command::parse("label 2").is_err());
    assert_eq!(
        Command::parse("rule space web Google Chrome"),
        Ok(Command::SpaceRule {
            space: "web".into(),
            app: "Google Chrome".into(),
            follow: false,
        })
    );
    assert_eq!(
        Command::parse("rule space web Safari --follow"),
        Ok(Command::SpaceRule {
            space: "web".into(),
            app: "Safari".into(),
            follow: true,
        })
    );
    assert_eq!(
        Command::parse("scratchpad term kitty"),
        Ok(Command::Scratchpad {
            name: "term".into(),
            app: "kitty".into(),
            grid: SCRATCHPAD_GRID,
        })
    );
    assert_eq!(
        Command::parse("scratchpad notes Sticky Notes 4:4:1:1:2:2"),
        Ok(Command::Scratchpad {
            name: "notes".into(),
            app: "Sticky Notes".into(),
            grid: [4, 4, 1, 1, 2, 2],
        })
    );
    assert_eq!(
        Command::parse("scratchpad toggle term"),
        Ok(Command::ScratchpadToggle("term".into()))
    );
    assert!(Command::parse("scratchpad term").is_err());
    assert!(Command::parse("scratchpad toggle").is_err());
    assert!(Command::parse("scratchpad term /kitty/").is_err());
    assert!(Command::parse("rule space web").is_err());
    assert!(Command::parse("rule space web --follow").is_err());
}

#[test]
fn parses_balance() {
    assert_eq!(Command::parse("balance"), Ok(Command::Balance));
    assert_eq!(Command::parse("balance area"), Ok(Command::BalanceArea));
    assert!(Command::parse("balance width").is_err());
    assert!(Command::parse("balance area now").is_err());
}

#[test]
fn parses_warp() {
    assert_eq!(
        Command::parse("warp left"),
        Ok(Command::Warp(Direction::Left))
    );
    assert_eq!(Command::parse("warp j"), Ok(Command::Warp(Direction::Down)));
    assert!(Command::parse("warp").is_err());
    assert!(Command::parse("warp left now").is_err());
}

#[test]
fn parses_grid_rules() {
    assert_eq!(
        Command::parse("rule grid 4:4:3:0:1:1 System Settings"),
        Ok(Command::GridRule {
            grid: [4, 4, 3, 0, 1, 1],
            app: "System Settings".into(),
        })
    );
    assert!(Command::parse("rule grid 4:4:3:0:1:1").is_err());
    assert!(Command::parse("rule grid 4:4:3:0:2:1 Finder").is_err());
    assert!(Command::parse("rule grid 0:4:0:0:1:1 Finder").is_err());
    assert!(Command::parse("rule grid 4:4:0:0:1 Finder").is_err());
    assert!(Command::parse("rule grid a:4:0:0:1:1 Finder").is_err());
    assert_eq!(Command::parse("send 3"), Ok(Command::Send("3".into())));
    assert_eq!(
        Command::parse("send next"),
        Ok(Command::Send("next".into()))
    );
    assert!(Command::parse("send 3 now").is_err());
    assert_eq!(
        Command::parse("space web"),
        Ok(Command::Space("web".into()))
    );
    assert!(Command::parse("space").is_err());
    assert_eq!(
        Command::parse("layout coding float"),
        Ok(Command::Layout {
            space: "coding".into(),
            float: true
        })
    );
    assert_eq!(
        Command::parse("layout 3 bsp"),
        Ok(Command::Layout {
            space: "3".into(),
            float: false
        })
    );
    assert!(Command::parse("layout 3").is_err());
    assert!(Command::parse("layout 3 stack").is_err());
    assert!(Command::parse("send").is_err());
    assert!(Command::parse("send-display").is_err());
    assert!(Command::parse("send-display 0").is_err());
    assert!(Command::parse("send-display left").is_err());
    assert_eq!(
        Command::parse("send-display next"),
        Ok(Command::SendDisplay(DisplayTarget::Next))
    );
    assert_eq!(
        Command::parse("send-display 2"),
        Ok(Command::SendDisplay(DisplayTarget::Number(2)))
    );
    assert!(Command::parse("send 1 2").is_err());
}

#[test]
fn parses() {
    assert_eq!(
        Command::parse("focus left"),
        Ok(Command::Focus(Direction::Left))
    );
    assert_eq!(
        Command::parse("  swap   j "),
        Ok(Command::Swap(Direction::Down))
    );
    assert_eq!(
        Command::parse("resize up"),
        Ok(Command::Resize(Direction::Up, None))
    );
    assert_eq!(
        Command::parse("resize right 0.1"),
        Ok(Command::Resize(Direction::Right, Some(0.1)))
    );
    assert_eq!(Command::parse("toggle-split"), Ok(Command::ToggleSplit));
    assert_eq!(Command::parse("float"), Ok(Command::ToggleFloat));
    assert_eq!(Command::parse("zoom"), Ok(Command::Zoom(Zoom::Fullscreen)));
    assert_eq!(
        Command::parse("zoom fullscreen"),
        Ok(Command::Zoom(Zoom::Fullscreen))
    );
    assert_eq!(
        Command::parse("zoom parent"),
        Ok(Command::Zoom(Zoom::Parent))
    );
    assert_eq!(Command::parse("raise-floating"), Ok(Command::RaiseFloating));
    assert_eq!(
        Command::parse("grid 6:6:1:1:4:4"),
        Ok(Command::Grid([6, 6, 1, 1, 4, 4]))
    );
    assert!(Command::parse("grid").is_err());
    assert!(Command::parse("grid 2:2:1:0:2:1").is_err());
    assert!(Command::parse("grid 2:2:0:0:1:1 extra").is_err());
    assert_eq!(
        Command::parse("config animation off"),
        Ok(Command::Config {
            key: "animation".into(),
            args: vec!["off".into()]
        })
    );
    assert_eq!(
        Command::parse("config gap"),
        Ok(Command::Config {
            key: "gap".into(),
            args: vec![]
        })
    );
    assert_eq!(
        Command::parse("rule float System Settings"),
        Ok(Command::Rule {
            float: true,
            app: "System Settings".into()
        })
    );
}

#[test]
fn regex_rules() {
    assert_eq!(
        Command::parse("rule float /Cisco Webex/"),
        Ok(Command::Rule {
            float: true,
            app: "/Cisco Webex/".into()
        })
    );
    assert!(Command::parse("rule float /(/").is_err());
    assert!(Command::parse("rule space 2 /[/").is_err());
    assert!(Command::parse("rule grid 2:2:0:0:1:1 //").is_err());
}

#[test]
fn rejects() {
    assert!(Command::parse("").is_err());
    assert!(Command::parse("focus").is_err());
    assert!(Command::parse("focus sideways").is_err());
    assert!(Command::parse("focus left now").is_err());
    assert!(Command::parse("resize left 2").is_err());
    assert!(Command::parse("rotate 1").is_err());
    assert!(Command::parse("zoom big").is_err());
    assert!(Command::parse("zoom parent now").is_err());
    assert!(Command::parse("dance").is_err());
    assert!(Command::parse("config").is_err());
    assert!(Command::parse("rule float").is_err());
    assert!(Command::parse("rule hide Finder").is_err());
}

#[test]
fn query_can_ask_for_json() {
    assert_eq!(Command::parse("query"), Ok(Command::Query));
    assert_eq!(Command::parse("query --json"), Ok(Command::QueryJson));
    assert_eq!(Command::parse("query --spaces"), Ok(Command::QuerySpaces));
    assert!(Command::parse("query --xml").is_err());
}

#[test]
fn border_radius_rules() {
    assert_eq!(
        Command::parse("rule border_radius 0 Google Chrome"),
        Ok(Command::BorderRadiusRule {
            radius: 0,
            app: "Google Chrome".into(),
        })
    );
    assert!(Command::parse("rule border_radius").is_err());
    assert!(Command::parse("rule border_radius 0").is_err());
    assert!(Command::parse("rule border_radius 99 kitty").is_err());
    assert!(Command::parse("rule border_radius round kitty").is_err());
}

#[test]
fn float_can_name_a_grid_cell() {
    assert_eq!(Command::parse("float"), Ok(Command::ToggleFloat));
    assert_eq!(
        Command::parse("float 6:6:1:1:4:4"),
        Ok(Command::ToggleFloatAt([6, 6, 1, 1, 4, 4]))
    );
    assert!(Command::parse("float nowhere").is_err());
    assert!(Command::parse("float 6:6:1:1:4:4 more").is_err());
}

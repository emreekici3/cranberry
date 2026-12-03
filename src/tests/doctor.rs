use super::*;

fn healthy() -> Facts {
    Facts {
        config: Some("/Users/me/.config/cranberry/cberryrc".into()),
        service: Some(("/opt/homebrew/opt/cranberry/bin/cberry".into(), true)),
        running: Some("1.0.0".into()),
        shortcuts_off: Vec::new(),
    }
}

fn fixes(facts: &Facts) -> Vec<String> {
    checks(facts, "1.0.0")
        .into_iter()
        .filter_map(|c| c.fix)
        .collect()
}

#[test]
fn a_healthy_mac_has_nothing_to_fix() {
    assert!(fixes(&healthy()).is_empty());
}

#[test]
fn a_missing_config_says_where_it_goes() {
    let facts = Facts {
        config: None,
        ..healthy()
    };
    assert!(fixes(&facts)[0].contains("cberryrc"));
}

#[test]
fn a_service_left_pointing_at_an_old_version_is_reinstalled() {
    let facts = Facts {
        service: Some((
            "/opt/homebrew/Cellar/cranberry/0.2.1/bin/cberry".into(),
            false,
        )),
        ..healthy()
    };
    let fix = &fixes(&facts)[0];
    assert!(
        fix.contains("is gone") && fix.contains("cberry install"),
        "{fix}"
    );
}

#[test]
fn no_service_says_to_install_it() {
    let facts = Facts {
        service: None,
        ..healthy()
    };
    assert!(fixes(&facts)[0].contains("cberry install"));
}

#[test]
fn nothing_running_mentions_accessibility() {
    let facts = Facts {
        running: None,
        shortcuts_off: vec![1],
        ..healthy()
    };
    let found = fixes(&facts);
    assert_eq!(
        found.len(),
        1,
        "shortcuts cannot be counted then: {found:?}"
    );
    assert!(found[0].contains("Accessibility"));
}

#[test]
fn an_old_version_still_running_is_restarted() {
    let facts = Facts {
        running: Some("0.9.0".into()),
        ..healthy()
    };
    assert!(fixes(&facts)[0].contains("cberry restart"));
}

#[test]
fn shortcuts_that_are_off_are_named() {
    let facts = Facts {
        shortcuts_off: vec![2, 3],
        ..healthy()
    };
    assert!(fixes(&facts)[0].contains("Switch to Desktop 2, 3"));
}

#[test]
fn the_report_marks_each_check() {
    let facts = Facts {
        config: None,
        ..healthy()
    };
    let report = report(&checks(&facts, "1.0.0"));
    assert!(report.lines().next().unwrap().starts_with("✗ Config"));
    assert!(report.lines().nth(1).unwrap().starts_with("✓ Service"));
}

#[test]
fn spaces_are_counted_from_the_label_listing() {
    assert_eq!(space_count("1\tgeneral\tcurrent\n2\t-\n3\tweb\n"), 3);
    assert_eq!(space_count(""), 0);
}

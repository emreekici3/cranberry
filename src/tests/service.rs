use super::*;

#[test]
fn plist_runs_the_binary_in_the_foreground() {
    let p = plist(
        Path::new("/Users/me/.cargo/bin/cberry"),
        "/Users/me/.cargo/bin:/usr/bin",
        Path::new("/tmp/out"),
        Path::new("/tmp/err"),
    );
    assert!(p.contains(&format!("<string>{LABEL}</string>")));
    assert!(
        p.contains("<string>/Users/me/.cargo/bin/cberry</string>\n        <string>run</string>")
    );
    assert!(p.contains("<key>RunAtLoad</key>\n    <true/>"));
    assert!(p.contains("<string>/Users/me/.cargo/bin:/usr/bin</string>"));
    assert!(p.contains("<string>/tmp/err</string>"));
}

#[test]
fn plist_escapes_paths() {
    let p = plist(
        Path::new("/a&b/<cberry>"),
        "x",
        Path::new("o"),
        Path::new("e"),
    );
    assert!(p.contains("/a&amp;b/&lt;cberry&gt;"));
}

#[test]
fn a_homebrew_binary_is_run_from_the_path_that_outlives_upgrades() {
    assert_eq!(
        stable_path(Path::new("/opt/homebrew/Cellar/cranberry/0.2.2/bin/cberry")),
        Path::new("/opt/homebrew/opt/cranberry/bin/cberry")
    );
    assert_eq!(
        stable_path(Path::new("/usr/local/Cellar/cranberry/0.2.2_1/bin/cberry")),
        Path::new("/usr/local/opt/cranberry/bin/cberry")
    );
}

#[test]
fn the_binary_is_read_back_from_the_plist() {
    let text = plist(
        Path::new("/a/cberry"),
        "/usr/bin",
        Path::new("/o"),
        Path::new("/e"),
    );
    assert_eq!(binary_in_plist(&text), Some("/a/cberry"));
    assert_eq!(binary_in_plist("<plist/>"), None);
}

#[test]
fn any_other_binary_stays_where_it_is() {
    for path in ["/Users/me/bin/cberry", "/usr/local/bin/cberry"] {
        assert_eq!(stable_path(Path::new(path)), Path::new(path));
    }
}

#[test]
fn service_path_puts_the_binary_first() {
    let path = service_path(Path::new("/Users/me/.cargo/bin/cberry"));
    assert!(path.starts_with("/Users/me/.cargo/bin:"));
    assert!(path.contains("/opt/homebrew/bin"));
    let path = service_path(Path::new("/usr/local/bin/cberry"));
    assert_eq!(path.matches("/usr/local/bin").count(), 1);
}

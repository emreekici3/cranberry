//! `cberry doctor`: looks at what cranberry needs and says what to do about
//! whatever is missing.

use crate::config::Config;
use crate::{ipc, service};

/// What was found on this Mac.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The config script, if there is one.
    pub config: Option<String>,
    /// The binary the login service runs, and whether it is still there.
    pub service: Option<(String, bool)>,
    /// The running window manager's version, or `None` if none answers. One
    /// too old to say gives `Some("older")`.
    pub running: Option<String>,
    /// The Spaces whose *Switch to Desktop N* shortcut is off.
    pub shortcuts_off: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: &'static str,
    /// What was found, when all is well.
    pub found: Option<String>,
    /// What is wrong and what to do about it.
    pub fix: Option<String>,
}

impl Check {
    fn ok(name: &'static str, found: impl Into<String>) -> Self {
        let found = Some(found.into());
        Self {
            name,
            found,
            fix: None,
        }
    }

    fn bad(name: &'static str, fix: impl Into<String>) -> Self {
        let fix = Some(fix.into());
        Self {
            name,
            found: None,
            fix,
        }
    }
}

/// What `facts` come to, for this `version` of cberry.
pub fn checks(facts: &Facts, version: &str) -> Vec<Check> {
    let config = match &facts.config {
        Some(path) => Check::ok("Config", path),
        None => Check::bad(
            "Config",
            "no config script: copy examples/cberryrc to ~/.config/cranberry/cberryrc",
        ),
    };
    let service = match &facts.service {
        Some((path, true)) => Check::ok("Service", path),
        Some((path, false)) => Check::bad(
            "Service",
            format!("{path} is gone: run `cberry install`, then `cberry restart`"),
        ),
        None => Check::bad("Service", "not installed: run `cberry install`"),
    };
    let running = match facts.running.as_deref() {
        Some(v) if v == version => Check::ok("Running", v),
        Some(v) => Check::bad(
            "Running",
            format!("version {v} is running, not {version}: run `cberry restart`"),
        ),
        None => Check::bad(
            "Running",
            "nothing answers: run `cberry start`, and enable cberry under System Settings > \
             Privacy & Security > Accessibility",
        ),
    };
    let shortcuts = if facts.running.is_none() {
        Check::ok("Shortcuts", "not checked: cranberry is not running")
    } else if facts.shortcuts_off.is_empty() {
        Check::ok("Shortcuts", "Switch to Desktop is on for every Space")
    } else {
        let spaces: Vec<String> = facts
            .shortcuts_off
            .iter()
            .map(ToString::to_string)
            .collect();
        Check::bad(
            "Shortcuts",
            format!(
                "Switch to Desktop {} is off: turn it on under System Settings > Keyboard > \
                 Keyboard Shortcuts > Mission Control",
                spaces.join(", ")
            ),
        )
    };
    vec![config, service, running, shortcuts]
}

/// The checks as lines to print.
pub fn report(checks: &[Check]) -> String {
    let mut out = String::new();
    for check in checks {
        let (mark, text) = match (&check.fix, &check.found) {
            (Some(fix), _) => ("✗", fix.as_str()),
            (None, found) => ("✓", found.as_deref().unwrap_or("")),
        };
        out.push_str(&format!("{mark} {:<10}{text}\n", check.name));
    }
    out
}

/// How many Spaces this display has, from a `label` listing.
fn space_count(listing: &str) -> usize {
    listing.lines().count()
}

/// Looks at this Mac.
pub fn facts() -> Facts {
    let socket = ipc::socket_path();
    let daemon = |line: &str| ipc::send(&socket, line).ok();
    let running = daemon("daemon-version")
        .map(|reply| reply.map_or_else(|_| "older".to_string(), |v| v.trim().to_string()));
    let spaces = daemon("label")
        .and_then(Result::ok)
        .map_or(0, |listing| space_count(&listing));
    Facts {
        config: Config::find_rc().map(|p| p.display().to_string()),
        service: service::binary().map(|p| {
            let there = p.exists();
            (p.display().to_string(), there)
        }),
        running,
        shortcuts_off: (1..=spaces).filter(|n| !shortcut_on(*n)).collect(),
    }
}

#[cfg(any(target_os = "macos", cberry_check_macos))]
fn shortcut_on(n: usize) -> bool {
    crate::platform::macos::desktop_shortcut_on(n)
}

#[cfg(not(any(target_os = "macos", cberry_check_macos)))]
fn shortcut_on(_n: usize) -> bool {
    true
}

#[cfg(test)]
#[path = "tests/doctor.rs"]
mod tests;

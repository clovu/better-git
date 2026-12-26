//! A short-lived macOS askpass process. Run before logging, database or GPUI
//! startup. Git/SSH own credential storage and host-key verification.
use std::process::{Command, ExitCode, Stdio};

// Static script; never interpolate the Git prompt into executable source.
const DIALOG: &str = r#"on run argv
    set question to item 1 of argv
    if item 2 of argv is "username" then
        set reply to display dialog question with title "Better Git · Git" default answer "" buttons {"Cancel", "OK"} default button "OK" cancel button "Cancel"
    else
        set reply to display dialog question with title "Better Git · Git" default answer "" with hidden answer buttons {"Cancel", "OK"} default button "OK" cancel button "Cancel"
    end if
    return text returned of reply
end run"#;

fn question(prompt: &str) -> Option<(String, &'static str)> {
    let lower = prompt.to_ascii_lowercase();
    if lower.starts_with("enter passphrase for key") {
        return Some(("Enter your SSH key passphrase".into(), "secret"));
    }
    if lower.ends_with("'s password: ") || lower.ends_with("'s password:") {
        return Some(("Enter your SSH password".into(), "secret"));
    }
    let kind = if lower.starts_with("username for ") {
        "username"
    } else if lower.starts_with("password for ") {
        "password"
    } else {
        return None;
    };
    let host = prompt
        .split_once("://")?
        .1
        .split('/')
        .next()?
        .rsplit('@')
        .next()?
        .trim_end_matches("': ")
        .trim_end_matches("':");
    if host.is_empty() || host.chars().any(char::is_control) {
        return None;
    }
    Some((format!("Git {kind} for {host}"), kind))
}
pub fn run() -> ExitCode {
    let Some((label, kind)) = std::env::args().nth(1).and_then(|p| question(&p)) else {
        return ExitCode::FAILURE;
    };
    // stdout connects straight to the requesting helper, never the app.
    let result = Command::new("/usr/bin/osascript")
        .args(["-e", DIALOG, "--", &label, kind])
        .stderr(Stdio::null())
        .status();
    if result.is_ok_and(|s| s.success()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn accepts_only_credential_prompts() {
        let prompt = super::question;
        assert_eq!(
            prompt("Password for 'https://user@example.org': ")
                .unwrap()
                .0,
            "Git password for example.org"
        );
        assert_eq!(
            prompt("Username for 'https://example.org': ").unwrap().1,
            "username"
        );
        assert_eq!(
            prompt("Enter passphrase for key '/example': ").unwrap().1,
            "secret"
        );
        assert!(prompt("Are you sure you want to continue connecting?").is_none());
    }
}

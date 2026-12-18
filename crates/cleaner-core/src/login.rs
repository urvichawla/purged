use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LABEL: &str = crate::APP_ID;
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE: &str = crate::APP_NAME;

pub fn agent_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

pub fn agent_plist(program: &Path) -> String {
    let program = program
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{program}</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n"
    )
}

pub fn is_on(home: &Path) -> bool {
    if cfg!(target_os = "windows") {
        let listed = crate::platform::registry_values(RUN_KEY)
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(VALUE));
        let blocked = crate::platform::registry_binary(APPROVED_KEY, VALUE)
            .is_some_and(|state| crate::startup::is_off(&state));
        return listed && !blocked;
    }
    agent_path(home).is_file()
}

pub fn set(home: &Path, on: bool) -> io::Result<()> {
    let program = std::env::current_exe()?;
    if cfg!(target_os = "windows") {
        let mut command = Command::new("reg");
        if on {
            command.args(["add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/f", "/d"]);
            command.arg(format!("\"{}\"", program.display()));
        } else {
            command.args(["delete", RUN_KEY, "/v", VALUE, "/f"]);
        }
        let status = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if on && crate::platform::registry_binary(APPROVED_KEY, VALUE).is_some() {
            let state = crate::startup::approved_state(true, std::time::SystemTime::now());
            crate::platform::registry_set_binary(APPROVED_KEY, VALUE, &state)?;
        }
        return if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("reg failed"))
        };
    }
    let path = agent_path(home);
    if on {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, agent_plist(&program))
    } else if path.exists() {
        std::fs::remove_file(&path)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_runs_the_app_at_login() {
        let plist = agent_plist(Path::new(
            "/Applications/Purged & Co.app/Contents/MacOS/purged",
        ));
        assert!(plist.contains(&format!("<string>{}</string>", crate::APP_ID)));
        assert!(plist.contains("Purged &amp; Co.app"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }
}

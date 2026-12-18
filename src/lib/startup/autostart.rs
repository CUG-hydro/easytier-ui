//! Register only the current user's login, never an administrator session.
use std::{env, io, path::Path};

pub fn set(profile: Option<&Path>) -> io::Result<()> {
    let exe = env::current_exe()?;
    let profile = profile.map(std::path::absolute).transpose()?;
    platform::register(&exe, profile.as_deref())
}

pub use platform::enabled;
#[cfg(all(test, target_os = "macos"))]
pub(super) use platform::write_agent;

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::{fs, path::PathBuf};

    const LABEL: &str = "org.course-assistant.easytier-ui.login";

    fn agent() -> io::Result<PathBuf> {
        let home = env::home_dir().ok_or_else(|| io::Error::other("无法定位用户目录"))?;
        Ok(home.join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
    }

    pub fn enabled() -> io::Result<bool> {
        agent()?.try_exists()
    }

    fn xml(path: &Path) -> io::Result<String> {
        let path = path.to_str().ok_or_else(|| io::Error::other("路径不是 UTF-8"))?;
        Ok(path.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"))
    }

    pub(super) fn register(exe: &Path, profile: Option<&Path>) -> io::Result<()> {
        write_agent(&agent()?, exe, profile)
    }

    pub(crate) fn write_agent(path: &Path, exe: &Path, profile: Option<&Path>) -> io::Result<()> {
        let Some(profile) = profile else { return fs::remove_file(path) };
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
    <key>Label</key><string>{LABEL}</string>
    <key>ProgramArguments</key><array>
        <string>{}</string><string>--auto-connect</string><string>{}</string>
    </array>
    <key>RunAtLoad</key><true/>
</dict></plist>
"#,
            xml(exe)?,
            xml(profile)?
        );
        super::super::persist(path, plist.as_bytes())
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{os::windows::process::CommandExt, process::Command};

    // TUN requires elevation. Register from an elevated UI, not via a UAC prompt at every login.
    fn task(action: &str, exe: &Path, profile: &Path) -> io::Result<bool> {
        let output = Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("login.ps1")])
            .env("ET_ACTION", action)
            .env("ET_EXE", exe)
            .env("ET_PROFILE", profile)
            .output()?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(2) => Ok(false),
            _ => Err(io::Error::other("无法访问登录任务，请以管理员身份运行后重试")),
        }
    }

    pub fn enabled() -> io::Result<bool> {
        task("query", Path::new(""), Path::new(""))
    }

    pub(super) fn register(exe: &Path, profile: Option<&Path>) -> io::Result<()> {
        match profile {
            Some(path) => task("enable", exe, path)?,
            None => task("disable", exe, Path::new(""))?,
        };
        Ok(())
    }
}

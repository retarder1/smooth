//! The limits of a Claude plan for those who never open a terminal. Claude Code is asked for them in the background,
//! the way its documentation describes: `claude -p /usage`. That sends nothing to a model and uses up nothing.
//! Signing in is a matter between Claude Code and the browser; nothing in here reads or keeps what comes out of it.
use crate::jobs::{Link, Msg};
use smooth_core::i18n::tr;
use smooth_core::usage::{self, Plan};
use smooth_platform::util::{data_dir, now, thread};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Anthropic's own way to install it, for this user only.
const INSTALL: &str = "irm https://claude.ai/install.ps1 | iex";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    Installing,
    SigningIn,
}

fn program() -> Option<PathBuf> {
    let under = |var: &str, rest: &str| std::env::var_os(var).map(|d| PathBuf::from(d).join(rest));
    let known = [under("USERPROFILE", r".local\bin\claude.exe"), under("LOCALAPPDATA", r"Microsoft\WinGet\Links\claude.exe")];
    let path = std::env::var_os("PATH").unwrap_or_default();
    known.into_iter().flatten().chain(std::env::split_paths(&path).map(|d| d.join("claude.exe"))).find(|p| p.is_file())
}

/// Run something nobody sees. What it printed, and whether it was content; `None` when it took too long.
fn quietly(mut c: Command, patience: Duration) -> Option<(String, bool)> {
    // A folder without a project in it, so none is loaded.
    let dir = data_dir().join("claude");
    let _ = std::fs::create_dir_all(&dir);
    c.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    let mut p = c.spawn().ok()?;
    let mut out = p.stdout.take()?;
    // Read on the side: a full pipe would hold the program up.
    let text = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let since = Instant::now();
    loop {
        match p.try_wait() {
            Ok(Some(s)) => return Some((text.join().unwrap_or_default(), s.success())),
            Ok(None) if since.elapsed() < patience => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = p.kill();
                let _ = p.wait();
                return None;
            }
        }
    }
}
fn claude(args: &[&str]) -> Option<Command> {
    let mut c = Command::new(program()?);
    // The plan is asked about, not a key that may be there for other programs.
    c.args(args).env_remove("ANTHROPIC_API_KEY").env_remove("ANTHROPIC_AUTH_TOKEN");
    Some(c)
}

/// When it was asked last, and the last numbers that came.
static KEPT: Mutex<(Option<Instant>, Option<Plan>, bool)> = Mutex::new((None, None, false));

/// The plan, asked for at most every five minutes, and whether the last question was answered.
pub fn plan() -> (Option<Plan>, bool) {
    let mut kept = KEPT.lock().unwrap();
    if kept.0.is_none_or(|t| t.elapsed().as_secs() >= 290) {
        let args = ["-p", "/usage", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--safe-mode"];
        let said = claude(&args).and_then(|c| quietly(c, Duration::from_secs(40)));
        let plan = said.and_then(|(t, _)| usage::claude_report(&t, now()));
        kept.2 = plan.is_some();
        // Old numbers carry their age, so they may stay when there are no new ones.
        kept.1 = plan.or(kept.1.take());
        kept.0 = Some(Instant::now());
    }
    (kept.1.clone(), kept.2)
}

/// Install Claude Code if it is missing, and have it sign in. Only when the user asks for it.
pub fn set_up(link: &Link) {
    let link = link.clone();
    thread("claude", move || {
        let done = connect(&link);
        if done.is_ok() {
            *KEPT.lock().unwrap() = (None, None, false);
        }
        link.send(Msg::ClaudeSetUp(done));
    });
}
fn connect(link: &Link) -> Result<(), String> {
    if program().is_none() {
        link.send(Msg::ClaudeStep(Step::Installing));
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", INSTALL]);
        let _ = quietly(c, Duration::from_secs(15 * 60));
    }
    let missing = || tr("Claude Code could not be installed").to_string();
    let signed_in = || Some(quietly(claude(&["auth", "status"])?, Duration::from_secs(30)).is_some_and(|s| s.1));
    if signed_in().ok_or_else(missing)? {
        return Ok(());
    }
    link.send(Msg::ClaudeStep(Step::SigningIn));
    // It opens the browser itself and ends once the browser has reported back to it.
    let _ = quietly(claude(&["auth", "login", "--claudeai"]).ok_or_else(missing)?, Duration::from_secs(5 * 60));
    match signed_in() {
        Some(true) => Ok(()),
        _ => Err(tr("Nobody signed in").into()),
    }
}

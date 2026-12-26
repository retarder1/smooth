//! The limits the Claude app shows, for the bar. Read from its window, see `platform/claude_app.rs`.
use crate::jobs::{Link, Msg};
use smooth_core::i18n::tr;
use smooth_core::panel;
use smooth_core::usage::{self, Plan};
use smooth_platform::claude_app::{windows, App};
use smooth_platform::util::{data_dir, local_now, now, thread};
use smooth_platform::wins;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    Looking,
    /// It cannot be folded out from here, so the user has to.
    Waiting,
}
/// Why nothing was found, and what was there instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub why: &'static str,
    pub details: String,
}

/// One at a time: folding out twice at once would close it again.
static BUSY: Mutex<()> = Mutex::new(());
static CONNECTING: AtomicBool = AtomicBool::new(false);
/// When the limits were last folded out.
static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);

/// The last numbers, so that they are there again after a restart.
fn file() -> PathBuf {
    data_dir().join("claude-app.json")
}
fn keep(p: &Plan) {
    let windows: Vec<_> = p.windows.iter().map(|w| serde_json::json!({ "label": w.label, "used": w.used, "resets_at": w.resets_at, "minutes": w.length / 60 })).collect();
    let text = serde_json::json!({ "name": p.name, "seen": p.seen, "windows": windows }).to_string();
    let _ = smooth_core::store::write_atomic(&file(), text.as_bytes());
}
fn kept() -> Option<Plan> {
    let text = std::fs::read_to_string(file()).ok()?;
    let p = usage::own(&text, "", 0).pop()?;
    Some(Plan { id: "claude".into(), ..p })
}

/// The better of two readings: the one that knows about a model too, else the newer one.
fn better(a: Option<Plan>, b: Option<Plan>) -> Option<Plan> {
    if a.as_ref().is_some_and(panel::whole) || b.is_none() {
        a
    } else {
        b
    }
}
/// What the app shows right now.
fn shown(app: &App) -> Option<Plan> {
    windows().iter().fold(None, |best, w| better(best, panel::plan(&app.read(*w), now(), local_now())))
}
fn folded_out(app: &App) -> Option<Plan> {
    let mut found = None;
    for w in windows() {
        if app.unfold(w, |nodes| {
            found = better(found.take(), panel::plan(nodes, now(), local_now()));
            found.as_ref().is_some_and(panel::whole)
        }) {
            break;
        }
    }
    found
}

/// Called every minute. Every five minutes the limits are folded out for a moment, unless the user is in the app.
pub fn plan() -> Option<Plan> {
    let all = windows();
    if let (Ok(_one), false) = (BUSY.try_lock(), all.is_empty()) {
        if let Ok(app) = App::new() {
            let due = LOOKED.lock().unwrap().is_none_or(|t| t.elapsed() > Duration::from_secs(290));
            let away = !all.contains(&wins::foreground());
            let mut found = shown(&app);
            if due && away && !found.as_ref().is_some_and(panel::whole) {
                *LOOKED.lock().unwrap() = Some(Instant::now());
                found = better(folded_out(&app), found);
            }
            if let Some(p) = found {
                let p = panel::fill(p, kept().as_ref(), now());
                keep(&p);
                return Some(p);
            }
        }
    }
    kept()
}

/// Find the limits for the first time. Only when the user asks for it.
pub fn connect(link: &Link) {
    if CONNECTING.swap(true, SeqCst) {
        return;
    }
    let link = link.clone();
    thread("claude", move || {
        let done = look(&link);
        if let Ok((p, _)) = &done {
            keep(&panel::fill(p.clone(), kept().as_ref(), now()));
        }
        CONNECTING.store(false, SeqCst);
        link.send(Msg::ClaudeFound(done.map(|d| d.1)));
    });
}
/// The limits, and what to look into when the one of a model is missing.
fn look(link: &Link) -> Result<(Plan, Option<Trouble>), Trouble> {
    let _one = BUSY.lock().unwrap();
    let since = Instant::now();
    let trouble = |why, details| Trouble { why, details };
    if windows().is_empty() {
        return Err(trouble(tr("The Claude app is not open. Open it and try again"), "no window".into()));
    }
    let app = App::new().map_err(|e| trouble(tr("Windows does not let Smooth read the Claude app"), e.to_string()))?;
    let mut turns = 0;
    let mut best = None;
    // The app has its texts ready only some time after somebody has asked for the first time.
    while since.elapsed() < Duration::from_secs(if best.is_some() { 40 } else { 90 }) {
        best = better(shown(&app), best);
        if (turns == 2 || turns == 5) && !best.as_ref().is_some_and(panel::whole) {
            best = better(folded_out(&app), best);
        }
        if let Some(p) = best.take_if(|p| panel::whole(p)) {
            return Ok((p, None));
        }
        if turns == 5 {
            link.send(Msg::ClaudeStep(Step::Waiting));
        }
        turns += 1;
        std::thread::sleep(Duration::from_millis(700));
    }
    let nodes: Vec<_> = windows().iter().flat_map(|w| app.read(*w)).collect();
    if let Some(p) = best {
        return Ok((p, Some(trouble(tr("Only the limit for everything was found, none for a model"), panel::details(&nodes)))));
    }
    let why = if nodes.len() < 40 { tr("The Claude app does not show its texts to other programs") } else { tr("No limits found in the Claude app") };
    Err(trouble(why, panel::details(&nodes)))
}

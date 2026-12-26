//! What the window of the Claude app tells assistive technology. It is asked the way a screen reader asks, on this
//! computer only: nothing is typed or clicked, no file of the app is opened and nothing goes over the network.
use crate::util::{hwnd, id, process_path};
use smooth_core::panel::{opener, Node};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A page with more parts than this is not read to its end.
const MOST: usize = 20_000;

pub struct App {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
}

/// The windows of the app, the front one first.
pub fn windows() -> Vec<isize> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<isize>)).push(id(h)) };
        true.into()
    }
    let mut all: Vec<isize> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all.retain(|h| ours(*h));
    all
}
fn ours(h: isize) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd(h)).as_bool() || GetWindowTextLengthW(hwnd(h)) == 0 {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd(h), &mut class) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
        String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin") && process_path(pid).is_some_and(|p| p.to_lowercase().ends_with(r"\claude.exe"))
    }
}

impl App {
    /// Call from a worker thread: the app may take its time to answer.
    pub fn new() -> Result<App> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(u) = uia.cast::<IUIAutomation2>() {
                let _ = u.SetConnectionTimeout(4000);
                let _ = u.SetTransactionTimeout(8000);
            }
            let cache = uia.CreateCacheRequest()?;
            for p in
                [UIA_NamePropertyId, UIA_HelpTextPropertyId, UIA_ControlTypePropertyId, UIA_RangeValueValuePropertyId, UIA_RangeValueMaximumPropertyId, UIA_IsExpandCollapsePatternAvailablePropertyId]
            {
                cache.AddProperty(p)?;
            }
            cache.SetTreeScope(TreeScope_Subtree)?;
            Ok(App { uia, cache })
        }
    }
    /// Everything in one window, and the parts that fold out the limits.
    fn tree(&self, window: isize) -> Result<(Vec<Node>, Vec<IUIAutomationElement>)> {
        let (mut nodes, mut openers) = (vec![], vec![]);
        unsafe {
            // One question for the whole tree. Going through it part by part would take thousands.
            let root = self.uia.ElementFromHandleBuildCache(hwnd(window), &self.cache)?;
            let mut todo = vec![(root, 0u16)];
            while let Some((e, depth)) = todo.pop() {
                if nodes.len() >= MOST {
                    break;
                }
                let n = node(&e, depth);
                if opener(&n) {
                    openers.push(e.clone());
                }
                nodes.push(n);
                if let Ok(inside) = e.GetCachedChildren() {
                    // Backwards, because the last one in is the first one out.
                    for i in (0..inside.Length().unwrap_or(0)).rev() {
                        if let Ok(c) = inside.GetElement(i) {
                            todo.push((c, depth.saturating_add(1)));
                        }
                    }
                }
            }
        }
        Ok((nodes, openers))
    }
    pub fn read(&self, window: isize) -> Vec<Node> {
        self.tree(window).map(|t| t.0).unwrap_or_default()
    }
    /// Fold the limits out, read, and fold them in again. `seen` says when it has found them.
    pub fn unfold(&self, window: isize, mut seen: impl FnMut(&[Node]) -> bool) -> bool {
        let Ok((_, openers)) = self.tree(window) else { return false };
        for o in openers.iter().take(3) {
            let Ok(fold) = (unsafe { o.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) }) else { continue };
            // What is open already has been read, and is not ours to close.
            if unsafe { fold.CurrentExpandCollapseState() } != Ok(ExpandCollapseState_Collapsed) || unsafe { fold.Expand() }.is_err() {
                continue;
            }
            let found = (0..4).any(|_| {
                std::thread::sleep(Duration::from_millis(350));
                seen(&self.read(window))
            });
            unsafe {
                let _ = fold.Collapse();
            }
            if found {
                return true;
            }
        }
        false
    }
}

fn node(e: &IUIAutomationElement, depth: u16) -> Node {
    unsafe {
        let name = e.CachedName().map(|s| s.to_string()).unwrap_or_default();
        let text = if name.trim().is_empty() { e.CachedHelpText().map(|s| s.to_string()).unwrap_or_default() } else { name };
        let number = |p| e.GetCachedPropertyValue(p).ok().and_then(|v| f64::try_from(&v).ok());
        let bar = (e.CachedControlType() == Ok(UIA_ProgressBarControlTypeId)).then(|| {
            let most = number(UIA_RangeValueMaximumPropertyId).filter(|m| *m > 0.0)?;
            Some((number(UIA_RangeValueValuePropertyId)? / most).clamp(0.0, 1.0) as f32)
        });
        let folds = e.GetCachedPropertyValue(UIA_IsExpandCollapsePatternAvailablePropertyId).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
        Node { depth, text: text.trim().to_string(), bar: bar.flatten(), folds }
    }
}

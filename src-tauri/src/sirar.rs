//! Reads the SIRAR window through UI Automation. Read only: nothing here clicks,
//! types, or moves the focus.

use crate::screen::Node;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Reading {
    /// Another program is in front.
    NotInFront,
    /// SIRAR is in front but exposes no usable content.
    Unreadable,
    Nodes(Vec<Node>),
}

#[cfg(not(windows))]
mod platform {
    use super::Reading;

    pub struct Reader;
    impl Reader {
        pub fn new() -> Result<Self, String> {
            Ok(Reader)
        }
        pub fn read(&self) -> Reading {
            Reading::NotInFront
        }
    }
    pub fn beep() {}
}

#[cfg(windows)]
mod platform {
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, MB_ICONEXCLAMATION,
    };
    use windows::core::{Interface, PWSTR};

    use super::Reading;
    use crate::screen::{Kind, Node, Screen, recognize};

    const PROCESS: &str = "sirar.exe";
    /// Electron windows. Leaves out SIRAR's native Open and Print dialogs.
    const WINDOW_CLASS: &str = "Chrome_WidgetWin_1";
    /// Fewer elements than this is just the window frame, not a page.
    const MIN_NODES: usize = 8;
    const MAX_NODES: usize = 5000;
    const MAX_DEPTH: usize = 80;

    pub struct Reader {
        automation: IUIAutomation,
        cache: IUIAutomationCacheRequest,
    }

    impl Reader {
        /// Must be used only on the thread that created it.
        pub fn new() -> Result<Self, String> {
            let build = || -> windows::core::Result<Self> {
                unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                    let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
                    // A frozen SIRAR must not freeze the watcher.
                    if let Ok(a) = automation.cast::<IUIAutomation2>() {
                        let _ = a.SetConnectionTimeout(2000);
                        let _ = a.SetTransactionTimeout(3000);
                    }
                    let cache = automation.CreateCacheRequest()?;
                    // Values are deliberately not here: they are read later, box by box.
                    for property in [
                        UIA_NamePropertyId,
                        UIA_ControlTypePropertyId,
                        UIA_AutomationIdPropertyId,
                        UIA_IsPasswordPropertyId,
                    ] {
                        cache.AddProperty(property)?;
                    }
                    cache.SetTreeScope(TreeScope_Subtree)?;
                    cache.SetTreeFilter(&automation.ControlViewCondition()?)?;
                    Ok(Reader { automation, cache })
                }
            };
            build().map_err(|e| e.to_string())
        }

        pub fn read(&self) -> Reading {
            let window = unsafe { GetForegroundWindow() };
            if window.is_invalid() || !is_sirar(window) {
                return Reading::NotInFront;
            }
            let Ok(root) = (unsafe { self.automation.ElementFromHandleBuildCache(window, &self.cache) }) else {
                return Reading::Unreadable;
            };
            let (mut nodes, mut boxes) = (Vec::new(), Vec::new());
            walk(&root, 0, &mut nodes, &mut boxes);
            if nodes.len() < MIN_NODES {
                return Reading::Unreadable;
            }
            // On a login screen the text boxes are never read.
            if recognize(&nodes) != Screen::Login {
                for (index, element) in boxes {
                    nodes[index].value = value(&element).unwrap_or_default();
                }
            }
            Reading::Nodes(nodes)
        }
    }

    fn walk(
        element: &IUIAutomationElement,
        depth: usize,
        nodes: &mut Vec<Node>,
        boxes: &mut Vec<(usize, IUIAutomationElement)>,
    ) {
        if nodes.len() >= MAX_NODES || depth > MAX_DEPTH {
            return;
        }
        unsafe {
            let control_type = element.CachedControlType().map(|t| t.0).unwrap_or_default();
            let kind = match UIA_CONTROLTYPE_ID(control_type) {
                t if t == UIA_EditControlTypeId => Kind::Edit,
                t if t == UIA_TextControlTypeId => Kind::Text,
                _ => Kind::Other,
            };
            // If in doubt, treat it as a password.
            let password = element.CachedIsPassword().map(|p| p.as_bool()).unwrap_or(true);
            if kind == Kind::Edit && !password {
                boxes.push((nodes.len(), element.clone()));
            }
            nodes.push(Node {
                depth,
                kind,
                control_type,
                name: element.CachedName().map(|s| s.to_string()).unwrap_or_default(),
                automation_id: element.CachedAutomationId().map(|s| s.to_string()).unwrap_or_default(),
                password: kind == Kind::Edit && password,
                value: String::new(),
            });
            // Fails when there are no children.
            let Ok(children) = element.GetCachedChildren() else { return };
            for i in 0..children.Length().unwrap_or(0) {
                if let Ok(child) = children.GetElement(i) {
                    walk(&child, depth + 1, nodes, boxes);
                }
            }
        }
    }

    fn value(element: &IUIAutomationElement) -> Option<String> {
        unsafe {
            let pattern: IUIAutomationValuePattern = element.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
            pattern.CurrentValue().ok().map(|s| s.to_string())
        }
    }

    fn is_sirar(window: HWND) -> bool {
        unsafe {
            let mut class = [0u16; 64];
            let length = GetClassNameW(window, &mut class) as usize;
            if String::from_utf16_lossy(&class[..length]) != WINDOW_CLASS {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            let found =
                QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
            let _ = CloseHandle(process);
            found.is_ok()
                && String::from_utf16_lossy(&path[..length as usize])
                    .rsplit('\\')
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case(PROCESS))
        }
    }

    pub fn beep() {
        let _ = unsafe { MessageBeep(MB_ICONEXCLAMATION) };
    }
}

pub use platform::{Reader, beep};

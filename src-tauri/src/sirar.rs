//! Reads the SIRAR window through UI Automation, in front or in the background.
//!
//! The only things it can change in SIRAR are the login boxes, the certificate row, and
//! the two buttons in `login.rs`. It uses no mouse, keyboard or focus.

use crate::screen::Node;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Reading {
    /// There is no SIRAR window.
    NotRunning,
    /// SIRAR is open but exposes no usable content.
    Unreadable,
    Page(Page),
}

pub struct Page {
    pub nodes: Vec<Node>,
    /// SIRAR is the active window.
    pub front: bool,
    /// The live elements, in the same order as `nodes`.
    #[cfg(windows)]
    elements: Vec<windows::Win32::UI::Accessibility::IUIAutomationElement>,
}

#[cfg(not(windows))]
mod platform {
    use super::{Page, Reading};

    const ONLY: &str = "Disponibil doar pe Windows.";

    pub struct Reader;
    impl Reader {
        pub fn new() -> Result<Self, String> {
            Ok(Reader)
        }
        pub fn read(&self) -> Reading {
            Reading::NotRunning
        }
        pub fn write(&self, _: &Page, _: usize, _: &str) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn holds(&self, _: &Page, _: usize, _: &str) -> bool {
            false
        }
        pub fn press(&self, _: &Page, _: usize) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn pick(&self, _: &Page, _: usize) -> Result<bool, String> {
            Err(ONLY.into())
        }
    }
    pub fn beep() {}
    pub fn in_front() -> bool {
        false
    }
    pub fn hide(window: &tauri::WebviewWindow) {
        let _ = window.hide();
    }
    pub fn show(window: &tauri::WebviewWindow, _activate: bool) {
        let _ = window.show();
    }
}

#[cfg(windows)]
mod platform {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        MB_ICONEXCLAMATION, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::{BOOL, BSTR, Interface, PWSTR};

    use super::{Page, Reading};
    use crate::login::{CONFIRM, SUBMIT};
    use crate::screen::normalize;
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
                        UIA_IsEnabledPropertyId,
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
            let Some(window) = find_window() else { return Reading::NotRunning };
            let front = window == unsafe { GetForegroundWindow() };
            let Ok(root) = (unsafe { self.automation.ElementFromHandleBuildCache(window, &self.cache) }) else {
                return Reading::Unreadable;
            };
            let (mut nodes, mut elements) = (Vec::new(), Vec::new());
            walk(&root, 0, &mut nodes, &mut elements);
            if nodes.len() < MIN_NODES {
                return Reading::Unreadable;
            }
            // On a login screen the text boxes are never read.
            if recognize(&nodes) != Screen::Login {
                for (node, element) in nodes.iter_mut().zip(&elements) {
                    if node.kind == Kind::Edit && !node.password {
                        node.value = value(element).unwrap_or_default();
                    }
                }
            }
            Reading::Page(Page { nodes, front, elements })
        }

        /// Puts text in a box of the page, replacing what was there.
        pub fn write(&self, page: &Page, index: usize, text: &str) -> Result<(), String> {
            unsafe {
                page.elements[index]
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|box_| box_.SetValue(&BSTR::from(text)))
                    .map_err(|_| "SIRAR nu permite completarea câmpurilor.".to_string())
            }
        }

        /// Whether a box holds this text. Never asks about password boxes.
        pub fn holds(&self, page: &Page, index: usize, text: &str) -> bool {
            !page.nodes[index].password && value(&page.elements[index]).as_deref() == Some(text)
        }

        /// Presses one of the two allowed buttons; refuses anything else.
        pub fn press(&self, page: &Page, index: usize) -> Result<(), String> {
            let element = &page.elements[index];
            unsafe {
                // Asked again now, in case the page changed under us.
                let name = element.CurrentName().map(|s| normalize(&s.to_string())).unwrap_or_default();
                if name != SUBMIT && name != CONFIRM {
                    return Err("Ecranul SIRAR s-a schimbat. Continuați dvs.".into());
                }
                element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .and_then(|button| button.Invoke())
                    .map_err(|_| "Nu pot apăsa butonul din SIRAR. Apăsați-l dvs.".to_string())
            }
        }

        /// Chooses a row of the certificate list. Ok(true) if SIRAR reports it as selected.
        pub fn pick(&self, page: &Page, index: usize) -> Result<bool, String> {
            let element = &page.elements[index];
            unsafe {
                if let Ok(row) =
                    element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    && row.Select().is_ok()
                {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if row.CurrentIsSelected().is_ok_and(|s| s.as_bool()) {
                        return Ok(true);
                    }
                }
                element
                    .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                    .and_then(|row| row.DoDefaultAction())
                    .map(|_| false)
                    .map_err(|_| "Nu pot alege certificatul. Alegeți dvs.".to_string())
            }
        }
    }

    /// The SIRAR window closest to the front, minimized ones last.
    fn find_window() -> Option<HWND> {
        unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
            unsafe {
                if IsWindowVisible(window).as_bool() && is_sirar(window) {
                    (*(found.0 as *mut Vec<HWND>)).push(window);
                }
            }
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM(&raw mut found as isize));
            found.iter().find(|w| !IsIconic(**w).as_bool()).or(found.first()).copied()
        }
    }

    pub fn in_front() -> bool {
        let window = unsafe { GetForegroundWindow() };
        !window.is_invalid() && is_sirar(window)
    }

    // Tauri's own show() would take the focus from SIRAR. It also remembers its own
    // visible state, so hiding has to go through here as well.
    pub fn hide(window: &tauri::WebviewWindow) {
        if let Ok(handle) = window.hwnd() {
            let _ = unsafe { ShowWindow(handle, SW_HIDE) };
        }
    }

    pub fn show(window: &tauri::WebviewWindow, activate: bool) {
        let Ok(handle) = window.hwnd() else { return };
        unsafe {
            if !activate {
                if !IsWindowVisible(handle).as_bool() {
                    let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
                }
                return;
            }
            let _ = ShowWindow(handle, if IsIconic(handle).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(handle);
        }
    }

    fn walk(
        element: &IUIAutomationElement,
        depth: usize,
        nodes: &mut Vec<Node>,
        elements: &mut Vec<IUIAutomationElement>,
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
            elements.push(element.clone());
            nodes.push(Node {
                depth,
                kind,
                control_type,
                name: element.CachedName().map(|s| s.to_string()).unwrap_or_default(),
                automation_id: element.CachedAutomationId().map(|s| s.to_string()).unwrap_or_default(),
                password: kind == Kind::Edit && password,
                enabled: element.CachedIsEnabled().is_ok_and(|e| e.as_bool()),
                value: String::new(),
            });
            // Fails when there are no children.
            let Ok(children) = element.GetCachedChildren() else { return };
            for i in 0..children.Length().unwrap_or(0) {
                if let Ok(child) = children.GetElement(i) {
                    walk(&child, depth + 1, nodes, elements);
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

pub use platform::{Reader, beep, hide, in_front, show};

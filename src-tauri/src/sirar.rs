//! Reads and fills in the SIRAR windows through UI Automation, without mouse, keyboard
//! or focus. It can press only the buttons in `PRESSABLE`: nothing that goes to the next
//! step or saves.

use crate::assist::{OPEN_REPORT, PRINT, UPLOAD};
use crate::login::{CONFIRM, SUBMIT};
use crate::screen::Node;

pub type WindowId = isize;

#[cfg_attr(not(windows), allow(dead_code))]
fn pressable(name: &str) -> bool {
    [SUBMIT, CONFIRM, OPEN_REPORT, UPLOAD].contains(&name) || PRINT.contains(&name)
}

pub struct Page {
    pub nodes: Vec<Node>,
    /// The live elements, in the same order as `nodes`.
    #[cfg(windows)]
    elements: Vec<windows::Win32::UI::Accessibility::IUIAutomationElement>,
}

#[cfg(not(windows))]
mod platform {
    use std::path::Path;

    use super::{Page, WindowId};

    const ONLY: &str = "Disponibil doar pe Windows.";

    pub struct Reader;
    impl Reader {
        pub fn new() -> Result<Self, String> {
            Ok(Reader)
        }
        pub fn read(&self, _: WindowId) -> Option<Page> {
            None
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
        pub fn uploaded(&self, _: &Page, _: usize) -> bool {
            false
        }
        pub fn open(&self, _: &Page, _: usize) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn selected_text(&self, _: &Page) -> Option<String> {
            None
        }
    }
    pub fn beep() {}
    pub fn area(_: WindowId) -> Option<(i32, i32, u32, u32)> {
        None
    }
    pub fn focus(_: WindowId) {}
    pub fn windows() -> Vec<WindowId> {
        Vec::new()
    }
    pub fn front() -> Option<WindowId> {
        None
    }
    pub fn assistant_in_front() -> bool {
        false
    }
    pub fn dialog(_: WindowId) -> Option<WindowId> {
        None
    }
    pub fn confirm_print(_: WindowId) -> Result<(), String> {
        Err(ONLY.into())
    }
    pub fn choose_file(_: WindowId, _: &Path) -> Result<(), String> {
        Err(ONLY.into())
    }
    pub fn screenshot(_: WindowId, _: &Path) -> Result<(), String> {
        Err(ONLY.into())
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
    use std::path::Path;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        BM_CLICK, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetDlgCtrlID, GetDlgItem,
        GetForegroundWindow, GetParent, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, LWA_ALPHA, MB_ICONEXCLAMATION, PostMessageW,
        SMTO_ABORTIFHUNG, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SendMessageTimeoutW, SetForegroundWindow,
        SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, WM_COMMAND, WM_GETTEXT, WM_SETTEXT, WS_EX_LAYERED,
    };
    use windows::core::{BOOL, BSTR, HSTRING, Interface, PWSTR};

    use super::{Page, UPLOAD, WindowId, pressable};
    use crate::screen::normalize;
    use crate::screen::{Kind, Node, Screen, recognize};

    const PROCESS: &str = "sirar.exe";
    /// Electron windows. Leaves out SIRAR's native Open and Print dialogs.
    const WINDOW_CLASS: &str = "Chrome_WidgetWin_1";
    /// Windows' own dialogs: Print and Open.
    const DIALOG_CLASS: &str = "#32770";
    const DIALOG_OK: i32 = 1;
    const DIALOG_CANCEL: i32 = 2;
    const DIALOG_FILE_NAME: i32 = 1148;
    const DIALOG_WAIT: Duration = Duration::from_secs(15);
    /// How long to watch one slot for its picture. After that the page is read as usual.
    const UPLOADED_WAIT: Duration = Duration::from_secs(3);
    /// Fewer elements than this is just the window frame, not a page.
    const MIN_NODES: usize = 8;
    const MAX_NODES: usize = 5000;
    const MAX_DEPTH: usize = 80;

    pub struct Reader {
        automation: IUIAutomation,
        cache: IUIAutomationCacheRequest,
    }

    struct Press(IUIAutomationInvokePattern);
    // Used only in the multithreaded apartment, where any thread may call it.
    unsafe impl Send for Press {}
    impl Press {
        fn run(self) {
            unsafe {
                let ready = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let _ = self.0.Invoke();
                drop(self);
                if ready {
                    CoUninitialize();
                }
            }
        }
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
                        UIA_HasKeyboardFocusPropertyId,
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

        /// None if the window exposes no usable content.
        pub fn read(&self, window: WindowId) -> Option<Page> {
            let root = unsafe { self.automation.ElementFromHandleBuildCache(handle(window), &self.cache) }.ok()?;
            let (mut nodes, mut elements) = (Vec::new(), Vec::new());
            walk(&root, 0, &mut nodes, &mut elements);
            if nodes.len() < MIN_NODES {
                return None;
            }
            // On a login screen the text boxes are never read.
            if recognize(&nodes) != Screen::Login {
                for (node, element) in nodes.iter_mut().zip(&elements) {
                    let choice = node.control_type == UIA_ComboBoxControlTypeId.0;
                    if (node.kind == Kind::Edit || choice) && !node.password {
                        node.value = value(element).unwrap_or_default();
                    }
                }
            }
            Some(Page { nodes, elements })
        }

        /// Puts text in a box of the page, replacing what was there.
        pub fn write(&self, page: &Page, index: usize, text: &str) -> Result<(), String> {
            let element = &page.elements[index];
            unsafe {
                element
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|box_| box_.SetValue(&BSTR::from(text)))
                    .or_else(|_| {
                        element
                            .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                                UIA_LegacyIAccessiblePatternId,
                            )?
                            .SetValue(&HSTRING::from(text))
                    })
                    .map_err(|_| "SIRAR nu permite completarea câmpurilor.".to_string())
            }
        }

        /// Whether a box holds this text. Never asks about password boxes.
        pub fn holds(&self, page: &Page, index: usize, text: &str) -> bool {
            !page.nodes[index].password && value(&page.elements[index]).is_some_and(|v| v.trim().to_lowercase() == text.to_lowercase())
        }

        /// Presses one of the allowed buttons; refuses anything else.
        pub fn press(&self, page: &Page, index: usize) -> Result<(), String> {
            let element = &page.elements[index];
            unsafe {
                // Asked again now, in case the page changed under us.
                let name = element.CurrentName().map(|s| normalize(&s.to_string())).unwrap_or_default();
                if !pressable(&name) {
                    return Err("Ecranul SIRAR s-a schimbat. Continuați dvs.".into());
                }
                if name == UPLOAD
                    && let Ok(item) =
                        element.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
                {
                    // Most slots are below the visible part of the page.
                    let _ = item.ScrollIntoView();
                }
                const FAILED: &str = "Nu pot apăsa butonul din SIRAR. Apăsați-l dvs.";
                let button: IUIAutomationInvokePattern =
                    element.GetCurrentPatternAs(UIA_InvokePatternId).map_err(|_| FAILED)?;
                if name == UPLOAD {
                    // SIRAR may answer only after the file dialog is closed, so it is not waited
                    // for. The dialog itself tells whether the press worked.
                    let press = Press(button);
                    std::thread::spawn(move || press.run());
                    return Ok(());
                }
                button.Invoke().map_err(|_| FAILED.to_string())
            }
        }

        /// Waits until the "Încarcă" button just used is no longer there, which means SIRAR has the
        /// picture. Asks only about that button, much quicker than reading the page again.
        pub fn uploaded(&self, page: &Page, index: usize) -> bool {
            let element = &page.elements[index];
            let gone = || {
                let name = unsafe { element.CurrentName() };
                (!name.is_ok_and(|n| normalize(&n.to_string()) == UPLOAD)).then_some(())
            };
            wait_up_to(UPLOADED_WAIT, gone).is_some()
        }

        /// Opens a choice box.
        pub fn open(&self, page: &Page, index: usize) -> Result<(), String> {
            let element = &page.elements[index];
            unsafe {
                element
                    .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                    .and_then(|list| list.Expand())
                    .or_else(|_| {
                        element
                            .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                                UIA_LegacyIAccessiblePatternId,
                            )?
                            .DoDefaultAction()
                    })
                    .map_err(|_| "Nu pot deschide lista. Alegeți dvs.".to_string())
            }
        }

        /// The text the inspector has selected on the page.
        pub fn selected_text(&self, page: &Page) -> Option<String> {
            let document = page.nodes.iter().position(|n| n.control_type == UIA_DocumentControlTypeId.0)?;
            unsafe {
                let text: IUIAutomationTextPattern =
                    page.elements[document].GetCurrentPatternAs(UIA_TextPatternId).ok()?;
                let range = text.GetSelection().ok()?.GetElement(0).ok()?;
                let selected = range.GetText(64).ok()?.to_string();
                Some(selected.trim().to_string()).filter(|s| !s.is_empty())
            }
        }

        /// Chooses a row of a list. Ok(true) if SIRAR reports it as selected.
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
                    .map_err(|_| "Nu pot alege din listă. Alegeți dvs.".to_string())
            }
        }
    }

    fn handle(window: WindowId) -> HWND {
        HWND(window as *mut _)
    }

    fn collect(visit: impl FnOnce(windows::Win32::UI::WindowsAndMessaging::WNDENUMPROC, LPARAM)) -> Vec<HWND> {
        unsafe extern "system" fn add(window: HWND, found: LPARAM) -> BOOL {
            unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        visit(Some(add), LPARAM(&raw mut found as isize));
        found
    }

    fn top_windows() -> Vec<HWND> {
        let mut found = collect(|add, list| {
            let _ = unsafe { EnumWindows(add, list) };
        });
        found.retain(|w| unsafe { IsWindowVisible(*w).as_bool() });
        found
    }

    /// The open SIRAR windows, the one closest to the front first and minimized ones last.
    pub fn windows() -> Vec<WindowId> {
        let mut found = top_windows();
        found.retain(|w| is_sirar(*w, WINDOW_CLASS));
        found.sort_by_key(|w| unsafe { IsIconic(*w).as_bool() });
        found.into_iter().map(|w| w.0 as WindowId).collect()
    }

    /// The SIRAR window the inspector is working in.
    pub fn front() -> Option<WindowId> {
        let window = unsafe { GetForegroundWindow() };
        (!window.is_invalid() && is_sirar(window, WINDOW_CLASS)).then_some(window.0 as WindowId)
    }

    /// Where the window is on the screen: left, top, width, height.
    pub fn area(window: WindowId) -> Option<(i32, i32, u32, u32)> {
        let mut area = RECT::default();
        unsafe {
            if IsIconic(handle(window)).as_bool() {
                return None;
            }
            GetWindowRect(handle(window), &mut area).ok()?;
        }
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        (width > 0 && height > 0).then_some((area.left, area.top, width as u32, height as u32))
    }

    /// Gives the keyboard back to SIRAR. Windows allows it only while the assistant is in front.
    pub fn focus(window: WindowId) {
        let _ = unsafe { SetForegroundWindow(handle(window)) };
    }

    /// The inspector clicked on the assistant, or Windows is just changing windows: no other
    /// program is being used.
    pub fn assistant_in_front() -> bool {
        let window = unsafe { GetForegroundWindow() };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        window.is_invalid() || process == std::process::id()
    }

    /// A Windows dialog opened from this SIRAR window.
    pub fn dialog(window: WindowId) -> Option<WindowId> {
        top_windows()
            .into_iter()
            .find(|d| {
                is_sirar(*d, DIALOG_CLASS) && unsafe { GetWindow(*d, GW_OWNER) }.is_ok_and(|o| o == handle(window))
            })
            .map(|d| d.0 as WindowId)
    }

    fn wait_for<T>(look: impl FnMut() -> Option<T>) -> Option<T> {
        wait_up_to(DIALOG_WAIT, look)
    }

    fn wait_up_to<T>(limit: Duration, mut look: impl FnMut() -> Option<T>) -> Option<T> {
        let started = Instant::now();
        loop {
            if let Some(found) = look() {
                return Some(found);
            }
            if started.elapsed() > limit {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Presses the dialog's main button and waits for the dialog to close.
    fn accept(window: WindowId, dialog: HWND) -> bool {
        unsafe {
            let Ok(button) = GetDlgItem(Some(dialog), DIALOG_OK) else { return false };
            if PostMessageW(Some(button), BM_CLICK, WPARAM(0), LPARAM(0)).is_err() {
                return false;
            }
        }
        wait_for(|| self::dialog(window).is_none().then_some(())).is_some()
    }

    /// Prints on the printer Windows has already selected in the dialog: the default one.
    pub fn confirm_print(window: WindowId) -> Result<(), String> {
        let dialog = wait_for(|| {
            let dialog = handle(dialog(window)?);
            let mut title = [0u16; 128];
            let length = unsafe { GetWindowTextW(dialog, &mut title) } as usize;
            let title = normalize(&String::from_utf16_lossy(&title[..length]));
            // Not, for example, an error message, which has the same class.
            ["print", "imprimare", "tiparire", "imprima"].iter().any(|t| title.contains(t)).then_some(dialog)
        })
        .ok_or("Nu a apărut fereastra de imprimare. Imprimați dvs.")?;
        if accept(window, dialog) { Ok(()) } else { Err("Verificați imprimanta: fereastra de imprimare a rămas deschisă.".into()) }
    }

    /// Types the path in the Open dialog and confirms it. The dialog must be the assistant's own:
    /// if this fails, it is closed, so that the next try can open a new one.
    pub fn choose_file(window: WindowId, file: &Path) -> Result<(), String> {
        let chosen = fill_dialog(window, file);
        if chosen.is_err()
            && let Some(dialog) = dialog(window)
        {
            press_in_dialog(handle(dialog), DIALOG_CANCEL);
            if wait_up_to(Duration::from_secs(2), || self::dialog(window).is_none().then_some(())).is_none() {
                // The inspector has to close it, so it must be seen.
                set_unseen(handle(dialog), false);
            }
        }
        chosen
    }

    /// Makes a window fully transparent, or normal again. It stays where it is and works the same.
    fn set_unseen(window: HWND, unseen: bool) {
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            let layered = WS_EX_LAYERED.0 as isize;
            if unseen {
                SetWindowLongPtrW(window, GWL_EXSTYLE, style | layered);
                let _ = SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA);
            } else {
                let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongPtrW(window, GWL_EXSTYLE, style & !layered);
            }
        }
    }

    fn press_in_dialog(dialog: HWND, button: i32) {
        // Works also while the dialog is not active, unlike a click on the button.
        let _ = unsafe { PostMessageW(Some(dialog), WM_COMMAND, WPARAM(button as usize), LPARAM(0)) };
    }

    fn fill_dialog(window: WindowId, file: &Path) -> Result<(), String> {
        let (dialog, name_box) = wait_for(|| {
            let dialog = handle(dialog(window)?);
            let parts = collect(|add, list| {
                let _ = unsafe { EnumChildWindows(Some(dialog), add, list) };
            });
            // The box itself, or inside up to two wrappers that carry the id.
            let is_name = |mut w: HWND| {
                (0..3).any(|_| unsafe {
                    let found = GetDlgCtrlID(w) == DIALOG_FILE_NAME;
                    w = GetParent(w).unwrap_or_default();
                    found
                })
            };
            let name_box = parts.into_iter().find(|w| class(*w) == "Edit" && is_name(*w))?;
            Some((dialog, name_box))
        })
        .ok_or("Nu a apărut fereastra de alegere a fișierului. Încărcați dvs.")?;
        // The inspector has nothing to do in it, so it does not flash up for every picture.
        set_unseen(dialog, true);
        const FAILED: &str = "Nu pot completa fișierul. Alegeți-l dvs.";
        let wanted = file.to_string_lossy().into_owned();
        let text: Vec<u16> = wanted.encode_utf16().chain([0]).collect();
        let shown = || {
            let mut now = vec![0u16; text.len() + 8];
            let mut length = 0usize;
            unsafe {
                SendMessageTimeoutW(
                    name_box, WM_GETTEXT, WPARAM(now.len()), LPARAM(now.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 3000,
                    Some(&mut length),
                );
            }
            String::from_utf16_lossy(&now[..length.min(now.len())])
        };
        let was_front = unsafe { GetForegroundWindow() } == dialog;
        let closed = || self::dialog(window).is_none().then_some(());
        // A dialog that is still opening may drop the text or the press: both are tried again.
        // Quickly at first, so that one dropped press does not cost seconds.
        let done = [150, 300, 600, 1000, 2000, 2000, 2000].into_iter().enumerate().any(|(time, wait)| {
            if shown() != wanted {
                let mut result = 0usize;
                unsafe {
                    SendMessageTimeoutW(
                        name_box, WM_SETTEXT, WPARAM(0), LPARAM(text.as_ptr() as isize), SMTO_ABORTIFHUNG, 3000,
                        Some(&mut result),
                    );
                }
            }
            std::thread::sleep(Duration::from_millis(10));
            if shown() == wanted {
                match unsafe { GetDlgItem(Some(dialog), DIALOG_OK) } {
                    Ok(button) if time % 2 == 0 => {
                        let _ = unsafe { PostMessageW(Some(button), BM_CLICK, WPARAM(0), LPARAM(0)) };
                    }
                    _ => press_in_dialog(dialog, DIALOG_OK),
                }
            }
            wait_up_to(Duration::from_millis(wait), closed).is_some()
        });
        if !done {
            return Err(FAILED.into());
        }
        // Windows should go back to SIRAR by itself. If not, the next picture would wait until
        // the inspector clicks on it.
        let back = || (front() == Some(window)).then_some(());
        if was_front && wait_up_to(Duration::from_millis(600), back).is_none() {
            let _ = unsafe { SetForegroundWindow(handle(window)) };
        }
        Ok(())
    }

    /// Saves the window as a PNG, without whatever is on top of it.
    pub fn screenshot(window: WindowId, file: &Path) -> Result<(), String> {
        const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
        let window = handle(window);
        let (width, height, mut pixels) = unsafe {
            let mut area = RECT::default();
            GetWindowRect(window, &mut area).map_err(|e| e.to_string())?;
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            if width <= 0 || height <= 0 {
                return Err("Fereastra SIRAR nu este vizibilă.".into());
            }
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(memory, bitmap.into());
            let drawn = PrintWindow(window, memory, FULL_CONTENT).as_bool();
            SelectObject(memory, previous);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(
                memory, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            if !drawn || lines != height {
                return Err("Captura de ecran nu a reușit.".into());
            }
            (width as u32, height as u32, pixels)
        };
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let write = || -> Result<(), png::EncodingError> {
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file)?), width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header()?.write_image_data(&pixels)
        };
        write().map_err(|e| format!("Captura de ecran nu a putut fi salvată: {e}"))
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
                // Boxes that take only numbers are "spinners".
                t if t == UIA_EditControlTypeId || t == UIA_SpinnerControlTypeId => Kind::Edit,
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
                focused: element.CachedHasKeyboardFocus().is_ok_and(|f| f.as_bool()),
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
            element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|pattern| pattern.CurrentValue())
                .or_else(|_| {
                    element
                        .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)?
                        .CurrentValue()
                })
                .ok()
                .map(|s| s.to_string())
        }
    }

    fn class(window: HWND) -> String {
        let mut class = [0u16; 64];
        let length = unsafe { GetClassNameW(window, &mut class) } as usize;
        String::from_utf16_lossy(&class[..length])
    }

    fn is_sirar(window: HWND, wanted_class: &str) -> bool {
        if class(window) != wanted_class {
            return false;
        }
        unsafe {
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

pub use platform::{
    Reader, area, assistant_in_front, beep, choose_file, confirm_print, dialog, focus, front, hide, screenshot, show,
    windows,
};

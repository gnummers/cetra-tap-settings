//! Cetra Tap Mute: one tap on a Cetra Open Wireless earbud mutes or unmutes the mic in Windows.
#![windows_subsystem = "windows"]

mod log;
mod mic;
mod sound;
mod tap;

use mic::Mic;
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::time::{Duration, Instant};
use tap::{Choice, Learner, Tap, Trigger};
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
use windows::Win32::UI::Input::HRAWINPUT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TITLE: PCWSTR = w!("Cetra Tap Mute");
const CLASS: PCWSTR = w!("CetraTapMuteWindow");
const SETTINGS: PCWSTR = w!("Software\\CetraTapMute");
const CLOSE_TO_TRAY: PCWSTR = w!("CloseToTray");
const EARBUD: PCWSTR = w!("Earbud");
const LEARNED_TAP: PCWSTR = w!("Tap");
/// Windows runs everything listed here when the user signs in.
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("CetraTapMute");
/// Start hidden in the tray.
const TRAY_OPTION: &str = "--tray";

const TRAY_EVENT: u32 = WM_APP + 1;
const SHOW_WINDOW: u32 = WM_APP + 2;
#[cfg(feature = "fake-taps")]
const FAKE_TAP: u32 = WM_APP + 3;

const ID_STATUS: usize = 10;
const ID_DETAIL: usize = 11;
const ID_TOGGLE: usize = 100;
const ID_CLOSE_TO_TRAY: usize = 101;
const ID_OPEN: usize = 102;
const ID_EXIT: usize = 103;
const ID_COPY_LOG: usize = 104;
const ID_EARBUD: usize = 105;
const ID_SET_UP: usize = 106;
const ID_START_WITH_WINDOWS: usize = 107;
const ID_ABOUT: usize = 108;

const ICON_APP: usize = 1;
const ICON_LIVE: usize = 2;
const ICON_MUTED: usize = 3;

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const WIDTH: i32 = 420;
const HEIGHT: i32 = 292;

/// Control id, then x, y, width and height at 100% scaling.
const LAYOUT: [(usize, i32, i32, i32, i32); 8] = [
    (ID_STATUS, 20, 16, 380, 36),
    (ID_DETAIL, 20, 56, 380, 44),
    (ID_TOGGLE, 20, 112, 250, 40),
    // The height here includes the open list.
    (ID_EARBUD, 20, 168, 250, 180),
    (ID_SET_UP, 280, 164, 120, 36),
    (ID_COPY_LOG, 280, 112, 120, 40),
    (ID_START_WITH_WINDOWS, 20, 216, 380, 26),
    (ID_CLOSE_TO_TRAY, 20, 246, 380, 26),
];

#[derive(Clone, Debug, PartialEq)]
enum State {
    Live(String),
    Muted(String),
    NoMic,
}

struct App {
    state: RefCell<Option<State>>,
    /// Set while this app is the one that muted the mic, so that closing it can unmute.
    muted_by_us: RefCell<Option<Mic>>,
    choice: Cell<Choice>,
    /// The tap learned with "Set up tap", if there is one.
    trigger: RefCell<Option<Trigger>>,
    learner: RefCell<Option<Learner>>,
    /// The result of the last set-up, shown until the choice changes.
    notice: Cell<Option<&'static str>>,
    /// Media keys this app holds. None are needed unless one was learned.
    keys: RefCell<Vec<u32>>,
    last_toggle: Cell<Option<Instant>>,
    shown: RefCell<String>,
    told_about_tray: Cell<bool>,
    taskbar_created: Cell<u32>,
    fonts: Cell<[HFONT; 2]>,
}

thread_local! {
    static APP: App = App {
        state: RefCell::new(None),
        muted_by_us: RefCell::new(None),
        choice: Cell::new(Choice::Either),
        trigger: RefCell::new(None),
        learner: RefCell::new(None),
        notice: Cell::new(None),
        keys: RefCell::new(Vec::new()),
        last_toggle: Cell::new(None),
        shown: RefCell::new(String::new()),
        told_about_tray: Cell::new(false),
        taskbar_created: Cell::new(0),
        fonts: Cell::new([HFONT::default(); 2]),
    };
}

fn main() -> Result<()> {
    unsafe {
        let in_tray = std::env::args().any(|a| a == TRAY_OPTION);
        let _single = CreateMutexW(None, true, w!("CetraTapMute"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let (false, Ok(running)) = (in_tray, FindWindowW(CLASS, None)) {
                let _ = SetForegroundWindow(running);
                let _ = PostMessageW(Some(running), SHOW_WINDOW, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        log::start();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon(ICON_APP, SM_CXICON),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let help = CreatePopupMenu()?;
        AppendMenuW(help, MF_STRING, ID_ABOUT, w!("&About"))?;
        let menu = CreateMenu()?;
        AppendMenuW(menu, MF_POPUP, help.0 as usize, w!("&Help"))?;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0), CLASS, TITLE, STYLE, CW_USEDEFAULT, CW_USEDEFAULT, WIDTH, HEIGHT,
            None, Some(menu), Some(instance), None,
        )?;
        if !in_tray {
            let _ = ShowWindow(window, SW_SHOWNORMAL);
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !IsDialogMessageW(window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if create(window).is_err() {
                    return LRESULT(-1);
                }
            }
            WM_HOTKEY => {
                let key = wparam.0 as u32;
                log::line(&format!("Media key {key:02x} received"));
                if APP.with(|a| a.learner.borrow().is_some()) {
                    learned(window, Trigger::Key(key));
                } else {
                    toggle(window);
                }
            }
            WM_INPUT => {
                if let Some(bytes) = log::button_report(HRAWINPUT(lparam.0 as *mut _)) {
                    on_report(window, &bytes);
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_TIMER => refresh(window),
            WM_COMMAND => match wparam.0 & 0xffff {
                ID_TOGGLE => {
                    log::line("Mute button or menu clicked");
                    toggle(window);
                }
                ID_EARBUD if (wparam.0 >> 16) as u32 == CBN_SELCHANGE => choose_earbud(window),
                ID_SET_UP => set_up_tap(window),
                ID_COPY_LOG => {
                    let text = match log::copy(window) {
                        Ok(()) => w!("Log copied"),
                        Err(_) => w!("Copy failed"),
                    };
                    let _ = SetDlgItemTextW(window, ID_COPY_LOG as i32, text);
                }
                ID_CLOSE_TO_TRAY => save_setting(CLOSE_TO_TRAY, close_to_tray(window) as u32),
                ID_START_WITH_WINDOWS => {
                    set_start_with_windows(is_checked(window, ID_START_WITH_WINDOWS));
                    check(window, ID_START_WITH_WINDOWS, starts_with_windows());
                }
                ID_ABOUT => about(window),
                ID_OPEN => show(window),
                ID_EXIT => {
                    let _ = DestroyWindow(window);
                }
                _ => {}
            },
            TRAY_EVENT => match lparam.0 as u32 {
                WM_LBUTTONUP => show(window),
                WM_RBUTTONUP => tray_menu(window),
                _ => {}
            },
            SHOW_WINDOW => show(window),
            // Test builds only: act on a tap without a headset.
            #[cfg(feature = "fake-taps")]
            FAKE_TAP => {
                let mut bytes = [0; 64];
                bytes[..7].copy_from_slice(&[0xcc, 0x22, 0x43, 0, 0, wparam.0 as u8, lparam.0 as u8]);
                on_report(window, &bytes);
            }
            WM_SIZE if wparam.0 == SIZE_MINIMIZED as usize => hide(window),
            WM_CLOSE => {
                if close_to_tray(window) {
                    hide(window);
                } else {
                    let _ = DestroyWindow(window);
                }
            }
            WM_CTLCOLORSTATIC => {
                let context = HDC(wparam.0 as *mut _);
                SetBkMode(context, TRANSPARENT);
                if GetDlgCtrlID(HWND(lparam.0 as *mut _)) as usize == ID_STATUS {
                    let live = APP.with(|a| matches!(*a.state.borrow(), Some(State::Live(_))));
                    SetTextColor(context, if live { COLORREF(0x35791a) } else { COLORREF(0x2a1cb8) });
                }
                return LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize);
            }
            WM_DPICHANGED => {
                let r = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                layout(window);
            }
            WM_ENDSESSION if wparam.0 != 0 => release_mic(),
            WM_DESTROY => {
                log::line("Closing");
                let _ = Shell_NotifyIconW(NIM_DELETE, &tray_data(window));
                release_mic();
                PostQuitMessage(0);
            }
            // Explorer restarted, so the tray icon has to be added again.
            _ if message != 0 && message == APP.with(|a| a.taskbar_created.get()) => add_tray_icon(window),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        LRESULT(0)
    }
}

unsafe fn create(window: HWND) -> Result<()> {
    let control = |class, text, style: u32, id: usize| {
        CreateWindowExW(
            WINDOW_EX_STYLE(0), class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            0, 0, 0, 0, Some(window), Some(HMENU(id as *mut _)), None, None,
        )
    };
    control(w!("STATIC"), w!(""), 0, ID_STATUS)?;
    control(w!("STATIC"), w!(""), 0, ID_DETAIL)?;
    control(w!("BUTTON"), w!("Mute"), WS_TABSTOP.0 | BS_PUSHBUTTON as u32, ID_TOGGLE)?;
    control(w!("COMBOBOX"), w!(""), WS_TABSTOP.0 | CBS_DROPDOWNLIST as u32, ID_EARBUD)?;
    for text in [w!("Either earbud"), w!("Left earbud"), w!("Right earbud"), w!("The tap I set up")] {
        SendDlgItemMessageW(window, ID_EARBUD as i32, CB_ADDSTRING, WPARAM(0), LPARAM(text.0 as isize));
    }
    let trigger = load_trigger();
    let choice = match load_setting(EARBUD) {
        Some(number) => Choice::from_number(number),
        // Versions 1.2 and 1.3 only had "Set up tap", so keep using what was learned there.
        None if trigger.is_some() => Choice::Learned,
        None => Choice::Either,
    };
    log::line(&format!("Learned tap: {}", trigger.as_ref().map_or("none".into(), Trigger::to_text)));
    APP.with(|a| {
        a.choice.set(choice);
        a.trigger.replace(trigger);
    });
    SendDlgItemMessageW(window, ID_EARBUD as i32, CB_SETCURSEL, WPARAM(choice as usize), LPARAM(0));
    control(w!("BUTTON"), w!("Set up tap"), WS_TABSTOP.0 | BS_PUSHBUTTON as u32, ID_SET_UP)?;
    control(w!("BUTTON"), w!("Copy log"), WS_TABSTOP.0 | BS_PUSHBUTTON as u32, ID_COPY_LOG)?;
    control(w!("BUTTON"), w!("Start with Windows"), WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, ID_START_WITH_WINDOWS)?;
    control(
        w!("BUTTON"), w!("Keep running in the tray when I close this window"),
        WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, ID_CLOSE_TO_TRAY,
    )?;
    check(window, ID_CLOSE_TO_TRAY, load_setting(CLOSE_TO_TRAY) == Some(1));
    let start = starts_with_windows();
    if start {
        // Write it again, in case the .exe was moved or replaced since.
        set_start_with_windows(true);
    }
    check(window, ID_START_WITH_WINDOWS, start);

    let dpi = GetDpiForWindow(window);
    let mut r = RECT { right: scale(WIDTH, dpi), bottom: scale(HEIGHT, dpi), ..Default::default() };
    AdjustWindowRectExForDpi(&mut r, STYLE, true, WINDOW_EX_STYLE(0), dpi)?;
    SetWindowPos(window, None, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER)?;
    layout(window);

    APP.with(|a| a.taskbar_created.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
    match Mic::list() {
        Ok(names) => log::line(&format!("Mics: {}", names.join(", "))),
        Err(e) => log::line(&format!("Could not list mics: {e}")),
    }
    log::line(&format!("Earbud: {choice:?}"));
    log::watch_buttons(window);
    add_tray_icon(window);
    refresh(window);
    SetTimer(Some(window), 1, 1000, None);
    Ok(())
}

fn scale(value: i32, dpi: u32) -> i32 {
    value * dpi as i32 / 96
}

unsafe fn layout(window: HWND) {
    let dpi = GetDpiForWindow(window);
    let font = |size, weight| {
        CreateFontW(
            -scale(size, dpi), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
        )
    };
    let fonts = [font(15, 400), font(26, 600)];
    for (id, x, y, width, height) in LAYOUT {
        if let Ok(control) = GetDlgItem(Some(window), id as i32) {
            let _ = MoveWindow(control, scale(x, dpi), scale(y, dpi), scale(width, dpi), scale(height, dpi), true);
            let font = fonts[(id == ID_STATUS) as usize];
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }
    }
    for old in APP.with(|a| a.fonts.replace(fonts)) {
        let _ = DeleteObject(old.into());
    }
}

unsafe fn icon(id: usize, metric: SYSTEM_METRICS_INDEX) -> HICON {
    let size = GetSystemMetrics(metric);
    let instance = GetModuleHandleW(None).unwrap_or_default();
    // LR_SHARED: Windows caches and frees these.
    LoadImageW(Some(instance.into()), PCWSTR(id as *const u16), IMAGE_ICON, size, size, LR_SHARED)
        .map(|handle| HICON(handle.0))
        .unwrap_or_default()
}

// ---- Mic ----

unsafe fn toggle(window: HWND) {
    let changed = Mic::find().and_then(|mic| {
        let mute = !mic.muted()?;
        mic.set_muted(mute)?;
        log::line(&format!("Set muted={mute} on {}, Windows now reports muted={}", mic.name, mic.muted()?));
        APP.with(|a| *a.muted_by_us.borrow_mut() = mute.then_some(mic));
        Ok(mute)
    });
    match changed {
        Ok(mute) => sound::beep(mute),
        Err(e) => log::line(&format!("Could not change the mic: {e}")),
    }
    refresh(window);
}

/// Never leave the mic muted with nothing running to unmute it.
fn release_mic() {
    if let Some(mic) = APP.with(|a| a.muted_by_us.take()) {
        let _ = mic.set_muted(false);
    }
}

/// Holds exactly the media keys that are needed now. Returns false if another program has one.
unsafe fn hold_keys(window: HWND) -> bool {
    let wanted = APP.with(|a| {
        if a.learner.borrow().is_some() {
            return tap::MEDIA_KEYS.to_vec();
        }
        match &*a.trigger.borrow() {
            Some(Trigger::Key(key)) if a.choice.get() == Choice::Learned => vec![*key],
            _ => Vec::new(),
        }
    });
    APP.with(|a| {
        let mut held = a.keys.borrow_mut();
        held.retain(|key| {
            let keep = wanted.contains(key);
            if !keep {
                let _ = UnregisterHotKey(Some(window), *key as i32);
            }
            keep
        });
        for key in &wanted {
            if !held.contains(key) && RegisterHotKey(Some(window), *key as i32, MOD_NOREPEAT, *key).is_ok() {
                held.push(*key);
                log::line(&format!("Got media key {key:02x}"));
            }
        }
        held.len() == wanted.len()
    })
}

unsafe fn refresh(window: HWND) {
    if APP.with(|a| a.learner.borrow().as_ref().is_some_and(|l| l.started.elapsed() > Learner::TIME)) {
        let heard = APP.with(|a| a.learner.take()).is_some_and(|l| l.heard_anything());
        log::line(&format!("Tap set-up timed out, heard something from the headset: {heard}"));
        APP.with(|a| {
            a.notice.set(Some(if heard {
                "Heard the headset, but no clear tap. Nothing was changed."
            } else {
                "No tap reached this PC. Nothing was changed."
            }))
        });
    }
    let has_keys = hold_keys(window);
    let state = Mic::find()
        .and_then(|mic| Ok(if mic.muted()? { State::Muted(mic.name) } else { State::Live(mic.name) }))
        .unwrap_or(State::NoMic);
    let before = APP.with(|a| a.state.replace(Some(state.clone())));
    if before.as_ref() != Some(&state) {
        log::line(&format!("Mic state: {state:?}"));
    }

    let (status, name, button) = match &state {
        State::Live(name) => ("Mic is live", name.as_str(), "Mute"),
        State::Muted(name) => ("Mic is muted", name.as_str(), "Unmute"),
        State::NoMic => ("No microphone found", "Connect the headset with its USB dongle.", "Mute"),
    };
    let choice = APP.with(|a| a.choice.get());
    let learning = APP.with(|a| a.learner.borrow().is_some());
    let hint = if learning {
        "Listening: tap an earbud once, wait 2 seconds, tap again."
    } else if let Some(notice) = APP.with(|a| a.notice.get()) {
        notice
    } else if choice == Choice::Learned && APP.with(|a| a.trigger.borrow().is_none()) {
        "Click Set up tap to choose your own tap."
    } else if !has_keys {
        "Taps aren't working: another program is using that key."
    } else {
        choice.hint()
    };
    let detail = format!("{name}\n{hint}");
    let shown = format!("{status}{detail}");
    if APP.with(|a| a.shown.replace(shown.clone())) == shown {
        return;
    }
    let set = |id: usize, text: &str| {
        let _ = SetDlgItemTextW(window, id as i32, &HSTRING::from(text));
    };
    set(ID_STATUS, status);
    set(ID_DETAIL, &detail);
    set(ID_TOGGLE, button);
    set(ID_SET_UP, if learning { "Listening..." } else { "Set up tap" });
    if let Ok(control) = GetDlgItem(Some(window), ID_TOGGLE as i32) {
        let _ = EnableWindow(control, state != State::NoMic);
    }
    let _ = InvalidateRect(Some(window), None, true);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &tray_data(window));
}

// ---- Tap ----

unsafe fn choose_earbud(window: HWND) {
    let number = SendDlgItemMessageW(window, ID_EARBUD as i32, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
    // Choosing from the list also cancels a set-up in progress.
    APP.with(|a| {
        a.learner.take();
        a.notice.set(None);
    });
    use_choice(window, Choice::from_number(number as u32));
}

unsafe fn use_choice(window: HWND, choice: Choice) {
    log::line(&format!("Earbud: {choice:?}"));
    APP.with(|a| a.choice.set(choice));
    save_setting(EARBUD, choice as u32);
    SendDlgItemMessageW(window, ID_EARBUD as i32, CB_SETCURSEL, WPARAM(choice as usize), LPARAM(0));
    refresh(window);
}

unsafe fn set_up_tap(window: HWND) {
    log::line("Tap set-up started");
    // Look again, in case the dongle was plugged in after the app started.
    log::watch_buttons(window);
    APP.with(|a| {
        a.notice.set(None);
        a.learner.replace(Some(Learner::new(Instant::now())));
    });
    refresh(window);
}

unsafe fn learned(window: HWND, trigger: Trigger) {
    log::line(&format!("Tap learned: {}", trigger.to_text()));
    save_trigger(&trigger);
    APP.with(|a| {
        a.learner.take();
        a.trigger.replace(Some(trigger));
        a.notice.set(Some("Tap found. Use it now to mute or unmute."));
        // The second tap of the set-up must not also mute.
        a.last_toggle.set(Some(Instant::now()));
    });
    use_choice(window, Choice::Learned);
}

unsafe fn on_report(window: HWND, bytes: &[u8]) {
    let now = Instant::now();
    if APP.with(|a| a.learner.borrow().is_some()) {
        if let Some(trigger) = APP.with(|a| a.learner.borrow_mut().as_mut().and_then(|l| l.report(bytes, now))) {
            learned(window, trigger);
        }
        return;
    }
    let tap = Tap::from_report(bytes);
    let choice = APP.with(|a| a.choice.get());
    let wanted = match choice {
        Choice::Learned => APP.with(|a| matches!(&*a.trigger.borrow(), Some(Trigger::Report(r)) if r == bytes)),
        _ => tap.as_ref().is_some_and(|tap| choice.wants(tap)),
    };
    // Tapping both earbuds together sends two reports, which should count as one tap.
    let recent = wanted && APP.with(|a| a.last_toggle.get()).is_some_and(|last| now - last < Duration::from_millis(400));
    if wanted || tap.is_some() {
        let what = tap.map_or("Learned tap".to_string(), |tap| format!("{:?} earbud, taps: {}", tap.earbud, tap.count));
        let action = if recent { "too soon, ignored" } else if wanted { "toggling" } else { "not the chosen tap, ignored" };
        log::line(&format!("{what} ({action})"));
    }
    if wanted && !recent {
        APP.with(|a| a.last_toggle.set(Some(now)));
        toggle(window);
    }
}

// ---- Window and tray ----

unsafe fn show(window: HWND) {
    let _ = ShowWindow(window, SW_SHOWNORMAL);
    let _ = SetForegroundWindow(window);
}

unsafe fn about(window: HWND) {
    let text = HSTRING::from(concat!(
        "Cetra Tap Mute ", env!("CARGO_PKG_VERSION"), "\n\n",
        "Mutes your mic with one tap on a ROG Cetra Open Wireless earbud.\n\n",
        "Thank you to Blight for his help testing and his ideas!\n\n",
        "https://github.com/gnummers/cetra-tap-settings\n",
        "Unofficial, not made by or connected with ASUS.",
    ));
    let _ = MessageBoxIndirectW(&MSGBOXPARAMSW {
        cbSize: size_of::<MSGBOXPARAMSW>() as u32,
        hwndOwner: window,
        hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
        lpszText: PCWSTR(text.as_ptr()),
        lpszCaption: w!("About Cetra Tap Mute"),
        dwStyle: MB_OK | MB_USERICON,
        lpszIcon: PCWSTR(ICON_APP as *const u16),
        ..Default::default()
    });
}

unsafe fn hide(window: HWND) {
    let _ = ShowWindow(window, SW_HIDE);
    if !APP.with(|a| a.told_about_tray.replace(true)) {
        let mut data = tray_data(window);
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        put(&mut data.szInfoTitle, "Still running");
        put(&mut data.szInfo, "Click the thumbs-up icon near the clock to open it again.");
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

unsafe fn add_tray_icon(window: HWND) {
    let _ = Shell_NotifyIconW(NIM_ADD, &tray_data(window));
}

unsafe fn tray_data(window: HWND) -> NOTIFYICONDATAW {
    let (id, tip) = APP.with(|a| match &*a.state.borrow() {
        Some(State::Live(name)) => (ICON_LIVE, format!("Live: {name}")),
        Some(State::Muted(name)) => (ICON_MUTED, format!("Muted: {name}")),
        _ => (ICON_APP, "No microphone found".to_string()),
    });
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_EVENT,
        hIcon: icon(id, SM_CXSMICON),
        ..Default::default()
    };
    put(&mut data.szTip, &tip);
    data
}

/// Copies text into a fixed-size buffer, cut to fit and always ending in a zero.
fn put(buffer: &mut [u16], text: &str) {
    let room = buffer.len() - 1;
    buffer.fill(0);
    for (slot, unit) in buffer[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

unsafe fn tray_menu(window: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let muted = APP.with(|a| matches!(*a.state.borrow(), Some(State::Muted(_))));
    let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, w!("Open"));
    let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE, if muted { w!("Unmute") } else { w!("Mute") });
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Exit"));
    let mut at = POINT::default();
    let _ = GetCursorPos(&mut at);
    // Without this the menu stays open when the user clicks elsewhere.
    let _ = SetForegroundWindow(window);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, at.x, at.y, None, window, None);
    let _ = DestroyMenu(menu);
}

// ---- Settings ----

unsafe fn is_checked(window: HWND, id: usize) -> bool {
    SendDlgItemMessageW(window, id as i32, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == BST_CHECKED.0 as isize
}

unsafe fn check(window: HWND, id: usize, on: bool) {
    let state = if on { BST_CHECKED } else { BST_UNCHECKED };
    SendDlgItemMessageW(window, id as i32, BM_SETCHECK, WPARAM(state.0 as usize), LPARAM(0));
}

unsafe fn close_to_tray(window: HWND) -> bool {
    is_checked(window, ID_CLOSE_TO_TRAY)
}

unsafe fn starts_with_windows() -> bool {
    RegGetValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, RRF_RT_REG_SZ, None, None, None).is_ok()
}

unsafe fn set_start_with_windows(on: bool) {
    let result = if on {
        let Ok(program) = std::env::current_exe() else { return };
        let command = format!("\"{}\" {TRAY_OPTION}", program.display());
        let text: Vec<u16> = command.encode_utf16().chain([0]).collect();
        RegSetKeyValueW(
            HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, Some(text.as_ptr() as *const _), (text.len() * 2) as u32,
        )
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
    };
    log::line(&format!("Start with Windows: {on}, saved: {}", result.is_ok()));
}

/// Reads a saved number, or None if it was never saved.
unsafe fn load_setting(name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let read = RegGetValueW(
        HKEY_CURRENT_USER, SETTINGS, name, RRF_RT_REG_DWORD, None,
        Some(&mut value as *mut u32 as *mut _), Some(&mut size),
    );
    read.is_ok().then_some(value)
}

unsafe fn save_setting(name: PCWSTR, value: u32) {
    let _ = RegSetKeyValueW(HKEY_CURRENT_USER, SETTINGS, name, REG_DWORD.0, Some(&value as *const u32 as *const _), 4);
}

unsafe fn load_trigger() -> Option<Trigger> {
    let mut text = [0u16; 2048];
    let mut size = size_of_val(&text) as u32;
    let read = RegGetValueW(
        HKEY_CURRENT_USER, SETTINGS, LEARNED_TAP, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut _), Some(&mut size),
    );
    read.is_ok().then(|| String::from_utf16_lossy(&text))
        .and_then(|text| Trigger::from_text(text.trim_end_matches('\0')))
}

unsafe fn save_trigger(trigger: &Trigger) {
    let text: Vec<u16> = trigger.to_text().encode_utf16().chain([0]).collect();
    let _ = RegSetKeyValueW(
        HKEY_CURRENT_USER, SETTINGS, LEARNED_TAP, REG_SZ.0, Some(text.as_ptr() as *const _), (text.len() * 2) as u32,
    );
}

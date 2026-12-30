//! The debug log: kept in memory for the Copy log button, and in
//! %LOCALAPPDATA%\CetraTapMute\log.txt (this run only) in case the app crashes.
use std::fs::{create_dir_all, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::core::{w, Result};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::*;

const MAX_LINES: usize = 1000;
const ASUS: &str = "VID_0B05";
const CF_UNICODETEXT: u32 = 13;

struct Log {
    lines: Vec<String>,
    file: Option<File>,
}

static LOG: Mutex<Log> = Mutex::new(Log { lines: Vec::new(), file: None });

pub fn line(text: &str) {
    let t = unsafe { GetLocalTime() };
    let line = format!("{:02}:{:02}:{:02}.{:03}  {text}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    let Ok(mut log) = LOG.lock() else { return };
    if let Some(file) = &mut log.file {
        let _ = writeln!(file, "{line}");
    }
    if log.lines.len() == MAX_LINES {
        // Keep the start-up lines, drop the oldest of the rest.
        log.lines.remove(30);
    }
    log.lines.push(line);
}

pub fn start() {
    if let Some(folder) = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("CetraTapMute")) {
        let _ = create_dir_all(&folder);
        if let Ok(mut log) = LOG.lock() {
            log.file = File::create(folder.join("log.txt")).ok();
        }
    }
    std::panic::set_hook(Box::new(|info| line(&format!("CRASH: {info}"))));
    line(&format!("Cetra Tap Mute {} on Windows build {}", env!("CARGO_PKG_VERSION"), windows_build()));
}

fn windows_build() -> String {
    let mut text = [0u16; 32];
    let mut size = size_of_val(&text) as u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuild"),
            RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut _), Some(&mut size),
        );
    }
    String::from_utf16_lossy(&text).trim_end_matches('\0').to_string()
}

pub fn copy(window: HWND) -> Result<()> {
    let text = LOG.lock().map(|log| log.lines.join("\r\n")).unwrap_or_default();
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(window))?;
        let copied = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2)?;
            std::ptr::copy_nonoverlapping(units.as_ptr(), GlobalLock(memory) as *mut u16, units.len());
            let _ = GlobalUnlock(memory);
            // The clipboard owns the memory from here on.
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0)))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        copied
    }
}

// ---- What media and headset buttons send, before Windows turns it into a key ----

/// Asks Windows for button reports from media controls and headsets only. Typing is not included.
pub fn watch_buttons(window: HWND) {
    let device = |page, usage| RAWINPUTDEVICE {
        usUsagePage: page, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: window,
    };
    // Consumer controls, telephony headset, telephony phone.
    let devices = [device(0x0c, 0x01), device(0x0b, 0x05), device(0x0b, 0x01)];
    match unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) } {
        Ok(()) => line("Watching media and headset buttons"),
        Err(e) => line(&format!("Could not watch media buttons: {e}")),
    }
}

pub fn button_report(input: HRAWINPUT) {
    let header = size_of::<RAWINPUTHEADER>();
    // u64 storage keeps the buffer aligned for RAWINPUT.
    let mut buffer = [0u64; 64];
    let mut size = size_of_val(&buffer) as u32;
    unsafe {
        let read = GetRawInputData(input, RID_INPUT, Some(buffer.as_mut_ptr() as *mut _), &mut size, header as u32);
        if read == u32::MAX || (read as usize) < size_of::<RAWINPUTHEADER>() + 8 {
            return line("A button report could not be read");
        }
        let raw = &*(buffer.as_ptr() as *const RAWINPUT);
        if raw.header.dwType != RIM_TYPEHID.0 {
            return;
        }
        let length = (raw.data.hid.dwSizeHid * raw.data.hid.dwCount) as usize;
        let start = header + 8;
        let all = std::slice::from_raw_parts(buffer.as_ptr() as *const u8, read as usize);
        let bytes = &all[start..(start + length).min(read as usize)];
        let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let name = device_name(raw.header.hDevice);
        let owner = if name.contains(ASUS) { "ASUS headset" } else { "other device" };
        line(&format!("Button report from {owner} {}: {}", short(&name), hex.join(" ")));
    }
}

/// Lists connected ASUS USB devices, so the log shows whether the dongle is there at all.
pub fn list_asus_devices() {
    let each = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    let mut found = Vec::new();
    unsafe {
        GetRawInputDeviceList(None, &mut count, each);
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 8];
        count = list.len() as u32;
        let read = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, each);
        if read == u32::MAX {
            return line("Could not list input devices");
        }
        for device in &list[..read as usize] {
            let name = device_name(device.hDevice);
            if name.contains(ASUS) {
                found.push(short(&name));
            }
        }
    }
    if found.is_empty() {
        line("ASUS button devices: none found (is the dongle plugged in?)");
    } else {
        line(&format!("ASUS button devices: {}", found.join(", ")));
    }
}

fn device_name(device: HANDLE) -> String {
    let mut text = [0u16; 512];
    let mut size = text.len() as u32;
    let read = unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_DEVICENAME, Some(text.as_mut_ptr() as *mut _), &mut size) };
    if read == u32::MAX {
        return String::new();
    }
    String::from_utf16_lossy(&text).trim_end_matches('\0').to_uppercase()
}

/// `\\?\HID#VID_0B05&PID_1CAC&MI_03&COL01#8&...` becomes `VID_0B05&PID_1CAC&MI_03&COL01`.
fn short(name: &str) -> String {
    name.split('#').nth(1).unwrap_or("(unknown)").to_string()
}

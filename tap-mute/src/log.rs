//! The debug log: kept in memory for the Copy log button, and in
//! %LOCALAPPDATA%\CetraTapMute\log.txt (this run only) in case the app crashes.
use crate::tap::hex;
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
const CETRA: &str = "VID_0B05&PID_1CAC";
/// The Cetra's private channel, where it reports taps: (usage page, usage).
const TAP_CHANNEL: (u16, u16) = (0xff00, 0x01);
/// Media controls, telephony headset, telephony phone.
const BUTTONS: [(u16, u16); 3] = [(0x0c, 0x01), (0x0b, 0x05), (0x0b, 0x01)];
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

/// Asks Windows for reports from media and headset buttons, and from every channel the Cetra has.
/// Keyboards and mice are never included. Safe to call again after a device is plugged in.
pub fn watch_buttons(window: HWND) {
    // Always included, so that a dongle plugged in later still works.
    let mut wanted = vec![TAP_CHANNEL];
    wanted.extend(BUTTONS);
    let channels = cetra_channels();
    if channels.is_empty() {
        line("Cetra: not found (is the dongle plugged in?)");
    }
    for (name, page, usage) in channels {
        line(&format!("Cetra channel {name}: page {page:04x} usage {usage:04x}"));
        // Page 1 is where keyboards and mice live.
        if page != 1 && !wanted.contains(&(page, usage)) {
            wanted.push((page, usage));
        }
    }
    for (page, usage) in wanted {
        let device = RAWINPUTDEVICE { usUsagePage: page, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
        if let Err(e) = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) } {
            line(&format!("Could not watch page {page:04x} usage {usage:04x}: {e}"));
        }
    }
}

/// Logs a report, and returns its bytes when it came from the Cetra.
pub fn button_report(input: HRAWINPUT) -> Option<Vec<u8>> {
    let header = size_of::<RAWINPUTHEADER>();
    // u64 storage keeps the buffer aligned for RAWINPUT.
    let mut buffer = [0u64; 256];
    let mut size = size_of_val(&buffer) as u32;
    unsafe {
        let read = GetRawInputData(input, RID_INPUT, Some(buffer.as_mut_ptr() as *mut _), &mut size, header as u32);
        if read == u32::MAX || (read as usize) < header + 8 {
            line("A button report could not be read");
            return None;
        }
        let raw = &*(buffer.as_ptr() as *const RAWINPUT);
        if raw.header.dwType != RIM_TYPEHID.0 {
            return None;
        }
        let name = device_name(raw.header.hDevice);
        let cetra = name.contains(CETRA);
        // Other devices can share the Cetra's private channel number. Those reports are not ours to log.
        if !cetra && !usage_of(raw.header.hDevice).is_some_and(|u| BUTTONS.contains(&u)) {
            return None;
        }
        let length = (raw.data.hid.dwSizeHid * raw.data.hid.dwCount) as usize;
        let start = header + 8;
        let all = std::slice::from_raw_parts(buffer.as_ptr() as *const u8, read as usize);
        let bytes = &all[start..(start + length).min(read as usize)];
        let owner = if cetra { "Cetra" } else { "another device" };
        line(&format!("Button report from {owner} {}: {}", short(&name), hex(&bytes[..bytes.len().min(24)], " ")));
        cetra.then(|| bytes.to_vec())
    }
}

/// Name, usage page and usage of every input channel on the Cetra's dongle.
fn cetra_channels() -> Vec<(String, u16, u16)> {
    let each = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    unsafe {
        GetRawInputDeviceList(None, &mut count, each);
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 8];
        count = list.len() as u32;
        let read = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, each);
        if read == u32::MAX {
            line("Could not list input devices");
            return Vec::new();
        }
        list[..read as usize]
            .iter()
            .map(|device| (device.hDevice, device_name(device.hDevice)))
            .filter(|(_, name)| name.contains(CETRA))
            .map(|(device, name)| {
                let (page, usage) = usage_of(device).unwrap_or((1, 0));
                (short(&name), page, usage)
            })
            .collect()
    }
}

/// Usage page and usage, or None for a keyboard or mouse.
fn usage_of(device: HANDLE) -> Option<(u16, u16)> {
    let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut size = info.cbSize;
    unsafe {
        let read = GetRawInputDeviceInfoW(Some(device), RIDI_DEVICEINFO, Some(&mut info as *mut _ as *mut _), &mut size);
        if read == u32::MAX || info.dwType != RIM_TYPEHID {
            return None;
        }
        Some((info.Anonymous.hid.usUsagePage, info.Anonymous.hid.usUsage))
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

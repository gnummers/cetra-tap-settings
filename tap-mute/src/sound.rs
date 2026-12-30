//! The confirmation beep, played on the headset rather than the default speakers.
use crate::{log, mic::name_of};
use std::time::Duration;
use windows::core::Result;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

const RATE: u32 = 48_000;
/// Silence first, because a wireless headset can swallow the start of a sound.
const LEAD_MS: u32 = 80;
const TONE_MS: u32 = 150;
const TAIL_MS: u32 = 40;
const VOLUME: f32 = 0.25;

/// Low beep: muted. High beep: live. Returns at once; the sound plays on its own thread.
pub fn beep(muted: bool) {
    std::thread::spawn(move || {
        match play(if muted { 400.0 } else { 900.0 }, "cetra") {
            Ok(name) => log::line(&format!("Beep played on {name}")),
            Err(e) => log::line(&format!("Could not play the beep: {e}")),
        }
    });
}

/// Plays on the first output whose name contains `wanted`, otherwise on the default output.
fn play(pitch: f32, wanted: &str) -> Result<String> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let (device, name) = find_output(wanted)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let total_ms = LEAD_MS + TONE_MS + TAIL_MS;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            // In units of 100 nanoseconds.
            i64::from(total_ms) * 10_000, 0, &format, None,
        )?;
        let samples = tone(pitch);
        let frames = (samples.len() as u32).min(client.GetBufferSize()?);
        let render: IAudioRenderClient = client.GetService()?;
        let buffer = render.GetBuffer(frames)? as *mut [i16; 2];
        for (i, sample) in samples[..frames as usize].iter().enumerate() {
            buffer.add(i).write_unaligned([*sample; 2]);
        }
        render.ReleaseBuffer(frames, 0)?;
        client.Start()?;
        std::thread::sleep(Duration::from_millis(u64::from(total_ms) + 100));
        client.Stop()?;
        Ok(name)
    }
}

unsafe fn find_output(wanted: &str) -> Result<(IMMDevice, String)> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    for i in 0..all.GetCount()? {
        let device = all.Item(i)?;
        let name = name_of(&device)?;
        if name.to_lowercase().contains(wanted) {
            return Ok((device, name));
        }
    }
    let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let name = name_of(&device)?;
    Ok((device, name))
}

fn tone(pitch: f32) -> Vec<i16> {
    let frames = |ms: u32| (RATE * ms / 1000) as usize;
    let length = frames(TONE_MS);
    // A short fade at each end avoids clicks.
    let fade = frames(8) as f32;
    let mut samples = vec![0; frames(LEAD_MS)];
    samples.extend((0..length).map(|i| {
        let edge = (i.min(length - i) as f32 / fade).min(1.0);
        let wave = (i as f32 * pitch * std::f32::consts::TAU / RATE as f32).sin();
        (wave * edge * VOLUME * f32::from(i16::MAX)) as i16
    }));
    samples.resize(samples.len() + frames(TAIL_MS), 0);
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;

    /// Makes a real sound. Run with: BEEP_ON="part of an output's name" cargo test -- --ignored
    #[test]
    #[ignore]
    fn beep_reaches_only_the_chosen_output() {
        let wanted = std::env::var("BEEP_ON").unwrap().to_lowercase();
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let meter = |name: &str| {
                let (device, name) = find_output(name).unwrap();
                (device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).unwrap(), name)
            };
            let (chosen, chosen_name) = meter(&wanted);
            let (default, default_name) = meter("no output has this name");
            assert_ne!(chosen_name, default_name, "choose an output that is not the default");
            let sound = std::thread::spawn(move || play(900.0, &wanted).unwrap());
            let (mut on_chosen, mut on_default) = (0f32, 0f32);
            while !sound.is_finished() {
                on_chosen = on_chosen.max(chosen.GetPeakValue().unwrap());
                on_default = on_default.max(default.GetPeakValue().unwrap());
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("{chosen_name}: peak {on_chosen}\n{default_name} (default): peak {on_default}");
            assert_eq!(sound.join().unwrap(), chosen_name);
            assert!(on_chosen > 0.05);
        }
    }
}

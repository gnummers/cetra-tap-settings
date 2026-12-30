//! The microphone's mute switch in Windows.
use windows::core::Result;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};

pub struct Mic {
    pub name: String,
    volume: IAudioEndpointVolume,
}

impl Mic {
    /// The Cetra's mic when it is connected, otherwise the default communications mic.
    pub fn find() -> Result<Mic> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            for i in 0..all.GetCount()? {
                let device = all.Item(i)?;
                let name = name_of(&device)?;
                if name.to_lowercase().contains("cetra") {
                    return Mic::open(&device, name);
                }
            }
            let device = devices.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
            let name = name_of(&device)?;
            Mic::open(&device, name)
        }
    }

    /// Every active mic, for the log.
    pub fn list() -> Result<Vec<String>> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            (0..all.GetCount()?).map(|i| name_of(&all.Item(i)?)).collect()
        }
    }

    fn open(device: &IMMDevice, name: String) -> Result<Mic> {
        Ok(Mic { name, volume: unsafe { device.Activate(CLSCTX_ALL, None)? } })
    }

    pub fn muted(&self) -> Result<bool> {
        Ok(unsafe { self.volume.GetMute()? }.as_bool())
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        unsafe { self.volume.SetMute(muted, std::ptr::null()) }
    }
}

pub fn name_of(device: &IMMDevice) -> Result<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?;
        Ok(value.to_string())
    }
}

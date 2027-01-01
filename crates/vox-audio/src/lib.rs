pub mod capture;
pub mod codec;
pub mod resample;
pub mod vad;

use cpal::traits::{DeviceTrait, HostTrait};
use vox_core::{VoxError, VoxErrorKind, VoxResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

pub fn list_input_devices() -> VoxResult<Vec<AudioDeviceInfo>> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());
    let devices = host
        .input_devices()
        .map_err(|e| VoxError::new(VoxErrorKind::AudioDeviceUnavailable, e.to_string()))?;

    let mut out = Vec::new();
    for dev in devices {
        if let Ok(name) = dev.name() {
            let is_default = default_name.as_deref() == Some(name.as_str());
            out.push(AudioDeviceInfo { name, is_default });
        }
    }
    Ok(out)
}

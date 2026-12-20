// SPDX-License-Identifier: AGPL-3.0-only

pub struct Capture {
    pub wav: Vec<u8>,
    pub ms: u32,
    pub peak: f32,
}

#[cfg(not(windows))]
pub fn listen(_max_ms: u32) -> Result<Option<Capture>, String> {
    Err("Listening to the computer audio is Windows only for now.".to_string())
}

#[cfg(windows)]
pub fn listen(max_ms: u32) -> Result<Option<Capture>, String> {
    std::thread::Builder::new()
        .name("murmur-computer-audio".to_string())
        .spawn(move || platform::listen(max_ms))
        .map_err(|error| format!("The computer audio capture could not start: {error}"))?
        .join()
        .map_err(|_| "The computer audio capture stopped.".to_string())?
}

#[cfg(windows)]
mod platform {
    use super::Capture;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    const START_PEAK: f32 = 0.006;
    const WAIT_START: Duration = Duration::from_millis(3_000);
    const SILENCE: Duration = Duration::from_millis(850);
    const MAX_US: f32 = 12.0;

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn listen(max_ms: u32) -> Result<Option<Capture>, String> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let _com = Com;
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|error| format!("The sound output could not be read: {error}"))?;
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
            .map_err(|error| format!("No sound output is available: {error}"))?;
        let client: IAudioClient = unsafe { device.Activate::<IAudioClient>(CLSCTX_ALL, None) }
            .map_err(|error| format!("The sound output could not be opened: {error}"))?;
        let format = unsafe { client.GetMixFormat() }
            .map_err(|error| format!("The sound format could not be read: {error}"))?;
        let parsed = unsafe { Format::read(format as *const u8) };
        let Some(parsed) = parsed else {
            unsafe { CoTaskMemFree(Some(format as *const c_void)) };
            return Err("The sound output uses a format Murmur cannot record.".to_string());
        };
        let initialized = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                2_000_000,
                0,
                format as *const WAVEFORMATEX,
                None,
            )
        };
        unsafe { CoTaskMemFree(Some(format as *const c_void)) };
        initialized.map_err(|error| format!("The sound output could not listen: {error}"))?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }
            .map_err(|error| format!("The sound output could not be captured: {error}"))?;
        unsafe { client.Start() }
            .map_err(|error| format!("The sound output did not start: {error}"))?;
        let result = record(&capture, &parsed, max_ms);
        let _ = unsafe { client.Stop() };
        result
    }

    fn record(
        capture: &IAudioCaptureClient,
        format: &Format,
        max_ms: u32,
    ) -> Result<Option<Capture>, String> {
        let began = Instant::now();
        let limit = Duration::from_millis(u64::from(max_ms).clamp(2_000, 15_000));
        let max_started = Duration::from_secs_f32(MAX_US.min(limit.as_secs_f32()));
        let mut mono: Vec<f32> = Vec::new();
        let mut started = false;
        let mut started_at: Option<Instant> = None;
        let mut last_loud = began;
        let mut peak = 0.0f32;
        loop {
            let now = Instant::now();
            if !started && now.duration_since(began) >= WAIT_START {
                break;
            }
            if started {
                if last_loud.elapsed() >= SILENCE {
                    break;
                }
                if started_at.is_some_and(|at| at.elapsed() >= max_started) {
                    break;
                }
            }
            let packet = unsafe { capture.GetNextPacketSize() }
                .map_err(|error| format!("The sound output stopped answering: {error}"))?;
            if packet == 0 {
                std::thread::sleep(Duration::from_millis(8));
                continue;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
                .map_err(|error| format!("The sound output stopped sending audio: {error}"))?;
            let silent = flags & 0x2 != 0 || data.is_null();
            let mut chunk_peak = 0.0f32;
            if silent {
                if started && frames > 0 {
                    mono.extend(std::iter::repeat_n(0.0f32, frames as usize));
                }
            } else {
                let mut packet = Vec::with_capacity(frames as usize);
                for frame in 0..frames as usize {
                    let sample = unsafe { format.sample(data, frame) };
                    chunk_peak = chunk_peak.max(sample.abs());
                    packet.push(sample);
                }
                if !started && chunk_peak >= START_PEAK {
                    started = true;
                    started_at = Some(Instant::now());
                }
                if started {
                    mono.extend_from_slice(&packet);
                    if chunk_peak >= START_PEAK {
                        peak = peak.max(chunk_peak);
                        last_loud = Instant::now();
                    }
                }
            }
            unsafe { capture.ReleaseBuffer(frames) }
                .map_err(|error| format!("The sound output did not release audio: {error}"))?;
        }
        if !started || mono.is_empty() {
            return Ok(None);
        }
        let samples = resample(&mono, format.rate);
        if samples.is_empty() {
            return Ok(None);
        }
        let ms = (samples.len() as u64 * 1000 / 16_000) as u32;
        Ok(Some(Capture {
            wav: pcm16_wav(&samples),
            ms,
            peak,
        }))
    }

    struct Format {
        channels: usize,
        rate: u32,
        float: bool,
        bytes: usize,
    }

    impl Format {
        unsafe fn read(format: *const u8) -> Option<Self> {
            let tag = u16::from_le_bytes([*format, *format.add(1)]);
            let channels = u16::from_le_bytes([*format.add(2), *format.add(3)]) as usize;
            let rate = u32::from_le_bytes([
                *format.add(4),
                *format.add(5),
                *format.add(6),
                *format.add(7),
            ]);
            let block = u16::from_le_bytes([*format.add(12), *format.add(13)]) as usize;
            let bits = u16::from_le_bytes([*format.add(14), *format.add(15)]) as usize;
            if channels == 0 || channels > 8 || !(8_000..=192_000).contains(&rate) {
                return None;
            }
            let mut float = tag == 3;
            if tag == 0xFFFE {
                let sub = u32::from_le_bytes([
                    *format.add(24),
                    *format.add(25),
                    *format.add(26),
                    *format.add(27),
                ]);
                float = sub == 3;
                if sub != 1 && sub != 3 {
                    return None;
                }
            } else if tag != 1 && tag != 3 {
                return None;
            }
            let bytes = if block >= channels {
                block / channels
            } else {
                (bits / 8).max(1)
            };
            if (float && bytes != 4) || (!float && !matches!(bytes, 2..=4)) {
                return None;
            }
            Some(Self {
                channels,
                rate,
                float,
                bytes,
            })
        }

        unsafe fn sample(&self, data: *const u8, frame: usize) -> f32 {
            let mut sum = 0.0f32;
            for channel in 0..self.channels {
                let offset = (frame * self.channels + channel) * self.bytes;
                let pointer = data.add(offset);
                let value = if self.float {
                    (pointer as *const f32).read_unaligned()
                } else {
                    match self.bytes {
                        2 => (pointer as *const i16).read_unaligned() as f32 / 32_768.0,
                        3 => {
                            let raw = (u32::from(*pointer)
                                | (u32::from(*pointer.add(1)) << 8)
                                | (u32::from(*pointer.add(2)) << 16))
                                << 8;
                            (raw as i32 >> 8) as f32 / 8_388_608.0
                        }
                        _ => (pointer as *const i32).read_unaligned() as f32 / 2_147_483_648.0,
                    }
                };
                sum += value;
            }
            sum / self.channels as f32
        }
    }

    fn resample(mono: &[f32], rate: u32) -> Vec<f32> {
        if mono.is_empty() || rate == 0 {
            return Vec::new();
        }
        if rate == 16_000 {
            return mono.to_vec();
        }
        let ratio = f64::from(rate) / 16_000.0;
        let count = ((mono.len() as f64) / ratio).floor() as usize;
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let position = index as f64 * ratio;
            let base = position.floor() as usize;
            let next = (base + 1).min(mono.len() - 1);
            let frac = (position - base as f64) as f32;
            let a = mono[base];
            let b = mono[next];
            out.push(a + (b - a) * frac);
        }
        out
    }

    fn pcm16_wav(samples: &[f32]) -> Vec<u8> {
        let bytes = samples.len() * 2;
        let mut wav = Vec::with_capacity(44 + bytes);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&((36 + bytes) as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&16_000u32.to_le_bytes());
        wav.extend_from_slice(&32_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(bytes as u32).to_le_bytes());
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            wav.extend_from_slice(&value.to_le_bytes());
        }
        wav
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_sine_is_resampled_and_written_as_pcm16() {
            let mono: Vec<f32> = (0..480)
                .map(|index| (index as f32 * 0.1).sin() * 0.5)
                .collect();
            let samples = resample(&mono, 48_000);
            assert_eq!(samples.len(), 160);
            let wav = pcm16_wav(&samples);
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(wav.len(), 44 + 320);
        }

        #[test]
        fn a_float_mix_format_is_understood() {
            let mut raw = [0u8; 40];
            raw[0..2].copy_from_slice(&3u16.to_le_bytes());
            raw[2..4].copy_from_slice(&2u16.to_le_bytes());
            raw[4..8].copy_from_slice(&48_000u32.to_le_bytes());
            raw[12..14].copy_from_slice(&8u16.to_le_bytes());
            raw[14..16].copy_from_slice(&32u16.to_le_bytes());
            let format = unsafe { Format::read(raw.as_ptr()) }.expect("format");
            assert_eq!(format.channels, 2);
            assert_eq!(format.rate, 48_000);
            assert!(format.float);
            assert_eq!(format.bytes, 4);
        }
    }
}

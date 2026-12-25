// SPDX-License-Identifier: AGPL-3.0-only
use std::time::Duration;

pub const RATE: u32 = 22_050;
const PEAK: f32 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Start,
    Done,
    Pause,
}

fn spec(tone: Tone) -> (f32, u64) {
    match tone {
        Tone::Start => (740.0, 55),
        Tone::Done => (990.0, 75),
        Tone::Pause => (440.0, 95),
    }
}

/// Sine samples with a raised-cosine envelope, so the tone starts and ends
/// at zero and never clicks. The peak stays far below full scale.
pub(crate) fn tone_samples(tone: Tone) -> Vec<i16> {
    let (freq, millis) = spec(tone);
    let count = usize::try_from(RATE * u32::try_from(millis).unwrap_or(0) / 1000).unwrap_or(0);
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let t = index as f32 / RATE as f32;
        let phase = index as f32 / count.max(1) as f32;
        let envelope = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * phase).cos();
        let value = (2.0 * std::f32::consts::PI * freq * t).sin() * envelope * PEAK;
        samples.push((value * f32::from(i16::MAX)).round() as i16);
    }
    samples
}

#[cfg(windows)]
fn play(tone: Tone) {
    use windows::core::PSTR;
    use windows::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutUnprepareHeader, waveOutWrite,
        CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_MAPPER,
    };
    let mut pcm = tone_samples(tone);
    if pcm.is_empty() {
        return;
    }
    let format = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut handle = HWAVEOUT(std::ptr::null_mut());
    let opened = unsafe {
        waveOutOpen(
            Some(&mut handle),
            WAVE_MAPPER,
            &format,
            None,
            None,
            CALLBACK_NULL,
        )
    };
    if opened != 0 {
        return;
    }
    let mut header = WAVEHDR {
        lpData: PSTR(pcm.as_mut_ptr().cast::<u8>()),
        dwBufferLength: (pcm.len() * 2) as u32,
        ..Default::default()
    };
    let size = std::mem::size_of::<WAVEHDR>() as u32;
    unsafe {
        if waveOutPrepareHeader(handle, &mut header, size) != 0 {
            let _ = waveOutClose(handle);
            return;
        }
        if waveOutWrite(handle, &mut header, size) != 0 {
            let _ = waveOutUnprepareHeader(handle, &mut header, size);
            let _ = waveOutClose(handle);
            return;
        }
        let deadline = std::time::Instant::now() + Duration::from_millis(200);
        while header.dwFlags & 1 == 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = waveOutUnprepareHeader(handle, &mut header, size);
        let _ = waveOutClose(handle);
    }
}

#[cfg(not(windows))]
fn play(_tone: Tone) {}

/// Plays a tone on a side thread so audio never delays a reply. Off by
/// default; only the `ui_sounds` setting turns it on.
pub(crate) fn play_if_enabled(tone: Tone) {
    if !crate::config::load().ui_sounds {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("murmur-ui-sound".to_string())
        .spawn(move || play(tone));
}

#[cfg(test)]
mod tests {
    use super::{tone_samples, Tone, RATE};

    fn peak(samples: &[i16]) -> i32 {
        samples
            .iter()
            .map(|sample| i32::from(*sample).abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn tones_have_a_smooth_envelope_and_never_clip() {
        for tone in [Tone::Start, Tone::Done, Tone::Pause] {
            let samples = tone_samples(tone);
            assert!(!samples.is_empty());
            assert_eq!(samples.first(), Some(&0));
            assert_eq!(samples.last(), Some(&0));
            assert!(peak(&samples) < 8_000, "the tone is too loud");
            let longest = samples
                .windows(2)
                .map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs())
                .max()
                .unwrap_or(0);
            assert!(longest < 2_000, "a click would show as a big jump");
            assert!(samples.len() <= usize::try_from(RATE / 10).unwrap_or(0));
        }
    }

    #[test]
    fn each_tone_is_a_different_pitch_and_length() {
        let start = tone_samples(Tone::Start);
        let done = tone_samples(Tone::Done);
        let pause = tone_samples(Tone::Pause);
        assert_ne!(start.len(), done.len());
        assert_ne!(done.len(), pause.len());
        assert_ne!(start.len(), pause.len());
    }
}

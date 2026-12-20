// SPDX-License-Identifier: AGPL-3.0-only
//! Short tones for dictation start, done and errors.

const RATE: u32 = 22_050;

fn notes(kind: &str) -> &'static [(f32, f32, f32)] {
    match kind {
        "start" => &[(660.0, 0.0, 0.075), (880.0, 0.06, 0.10)],
        "done" => &[(784.0, 0.0, 0.07), (1046.5, 0.065, 0.14)],
        "error" => &[(330.0, 0.0, 0.11), (247.0, 0.095, 0.16)],
        _ => &[],
    }
}

pub fn wave(kind: &str, volume: f32) -> Vec<u8> {
    let volume = volume.clamp(0.0, 1.0);
    let notes = notes(kind);
    if notes.is_empty() {
        return Vec::new();
    }
    let total = notes
        .iter()
        .map(|(_, start, length)| start + length)
        .fold(0.0_f32, f32::max);
    let count = (total * RATE as f32).ceil() as usize;
    let data = (count * 2) as u32;
    let mut out = Vec::with_capacity(44 + count * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for index in 0..count {
        let time = index as f32 / RATE as f32;
        let mut sample = 0.0_f32;
        for (frequency, start, length) in notes {
            let local = time - start;
            if local < 0.0 || local > *length {
                continue;
            }
            let progress = local / length;
            let attack = (local / 0.012).min(1.0);
            let release = ((1.0 - progress) / 0.35).clamp(0.0, 1.0);
            let envelope = attack * release * (1.0 - progress * 0.25);
            let angle = 2.0 * std::f32::consts::PI * frequency * local;
            let tone = angle.sin() + 0.22 * (angle * 2.0).sin();
            sample += tone * envelope / 1.22;
        }
        let value = (sample * volume * 0.32 * i16::MAX as f32)
            .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

#[cfg(windows)]
fn output(bytes: Vec<u8>) {
    use std::ffi::c_void;
    use std::sync::Mutex;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut c_void, flags: u32) -> i32;
    }

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    static HOLD: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let mut hold = HOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    unsafe {
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), SND_ASYNC);
        *hold = bytes;
        PlaySoundW(
            hold.as_ptr().cast::<u16>(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
fn output(_bytes: Vec<u8>) {}

pub fn play(kind: &str) {
    let config = dictate_core::settings::load();
    if !config.sounds {
        return;
    }
    let volume = config.sound_volume.clamp(0.0, 1.0);
    if volume <= 0.005 {
        return;
    }
    let bytes = wave(kind, volume);
    if !bytes.is_empty() {
        output(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::wave;

    fn samples(wav: &[u8]) -> Vec<i16> {
        wav[44..]
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect()
    }

    #[test]
    fn each_tone_is_a_complete_wav() {
        for (kind, length) in [("start", 3528), ("done", 4521), ("error", 5623)] {
            let wav = wave(kind, 0.6);
            assert_eq!(&wav[0..4], b"RIFF", "{kind}");
            assert_eq!(&wav[8..12], b"WAVE", "{kind}");
            assert_eq!(&wav[36..40], b"data", "{kind}");
            let data = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
            assert_eq!(data, wav.len() - 44, "{kind}");
            assert_eq!(samples(&wav).len(), length, "{kind}");
            assert!(samples(&wav).iter().any(|sample| *sample != 0), "{kind}");
        }
    }

    #[test]
    fn an_unknown_tone_or_silent_volume_makes_no_sound() {
        assert!(wave("other", 0.6).is_empty());
        let quiet = wave("start", 0.0);
        assert!(!quiet.is_empty());
        assert!(samples(&quiet).iter().all(|sample| *sample == 0));
    }

    #[test]
    fn volume_scales_the_peak_and_never_clips() {
        let soft = samples(&wave("done", 0.25));
        let loud = samples(&wave("done", 1.0));
        let soft_peak = soft.iter().map(|value| value.abs()).max().unwrap_or(0);
        let loud_peak = loud.iter().map(|value| value.abs()).max().unwrap_or(0);
        assert!(soft_peak > 0);
        assert!(loud_peak > soft_peak);
        assert!(loud_peak < i16::MAX);
    }
}

// SPDX-License-Identifier: AGPL-3.0-only
//! Optional spoken replies. Uses the speech engine built into Windows through
//! the WinRT synthesizer, in memory, with one short sentence at a time. A stop
//! request cuts playback within a few milliseconds through a generation counter.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;

const MAX_CHARS: usize = 500;
const SENTENCE_CHARS: usize = 180;

static GENERATION: AtomicU64 = AtomicU64::new(0);
static SPEAKING: AtomicBool = AtomicBool::new(false);
static JOBS: Mutex<Option<Sender<Job>>> = Mutex::new(None);

struct Job {
    parts: Vec<String>,
    generation: u64,
}

/// Splits a reply into short sentences so speech can start with the first one.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        current.push(c);
        let boundary = matches!(c, '.' | '!' | '?' | ';' | '\n');
        let next_space = chars.peek().is_none_or(|next| next.is_whitespace());
        if (boundary && next_space) || current.chars().count() >= SENTENCE_CHARS {
            let clean = current.trim();
            if !clean.is_empty() {
                parts.push(clean.to_string());
            }
            current.clear();
        }
    }
    let clean = current.trim();
    if !clean.is_empty() {
        parts.push(clean.to_string());
    }
    parts
}

/// True while a reply is being synthesized or played.
pub fn is_speaking() -> bool {
    SPEAKING.load(Ordering::SeqCst)
}

/// Speaks a short Murmur reply when the person turned voice replies on.
pub fn speak(text: &str) {
    if !crate::config::load().voice_replies {
        return;
    }
    let clean: String = text.trim().chars().take(MAX_CHARS).collect();
    if clean.is_empty() {
        return;
    }
    let parts = split_sentences(&clean);
    if parts.is_empty() {
        return;
    }
    stop();
    let generation = GENERATION.load(Ordering::SeqCst);
    SPEAKING.store(true, Ordering::SeqCst);
    for attempt in 0..2 {
        if let Some(sender) = worker_jobs() {
            if sender
                .send(Job {
                    parts: parts.clone(),
                    generation,
                })
                .is_ok()
            {
                return;
            }
        }
        if attempt == 0 {
            if let Ok(mut slot) = JOBS.lock() {
                *slot = None;
            }
        }
    }
    SPEAKING.store(false, Ordering::SeqCst);
}

fn worker_jobs() -> Option<Sender<Job>> {
    let mut slot = JOBS.lock().ok()?;
    if slot.is_none() {
        let (sender, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("murmur-voice".to_string())
            .spawn(move || worker(&receiver))
            .ok()?;
        *slot = Some(sender);
    }
    slot.clone()
}

/// Loads the speech engine and the audio device ahead of the first reply, so
/// the first sentence starts as fast as the later ones.
pub fn warm() {
    if crate::config::load().voice_replies {
        let _ = worker_jobs();
    }
}

/// Cuts any speech in progress; called on barge-in and when a new turn starts.
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    SPEAKING.store(false, Ordering::SeqCst);
}

fn worker(receiver: &mpsc::Receiver<Job>) {
    #[cfg(windows)]
    {
        let mut synth: Option<windows::Media::SpeechSynthesis::SpeechSynthesizer> =
            windows::Media::SpeechSynthesis::SpeechSynthesizer::new().ok();
        warm_audio();
        while let Ok(job) = receiver.recv() {
            let stale = || GENERATION.load(Ordering::SeqCst) != job.generation;
            if stale() {
                continue;
            }
            if synth.is_none() {
                synth = windows::Media::SpeechSynthesis::SpeechSynthesizer::new().ok();
            }
            let Some(engine) = synth.as_ref() else {
                SPEAKING.store(false, Ordering::SeqCst);
                break;
            };
            for part in &job.parts {
                if stale() {
                    break;
                }
                let Some(mut wave) = synthesize(engine, part) else {
                    break;
                };
                if stale() {
                    break;
                }
                play(&mut wave, &stale);
            }
            if GENERATION.load(Ordering::SeqCst) == job.generation {
                SPEAKING.store(false, Ordering::SeqCst);
            }
        }
    }
    #[cfg(not(windows))]
    {
        while let Ok(job) = receiver.recv() {
            if GENERATION.load(Ordering::SeqCst) == job.generation {
                SPEAKING.store(false, Ordering::SeqCst);
            }
        }
    }
}

#[cfg(windows)]
struct Wave {
    channels: u16,
    rate: u32,
    bits: u16,
    pcm: Vec<u8>,
}

#[cfg(windows)]
fn warm_audio() {
    use windows::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVE_MAPPER,
    };
    let format = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 1,
        nSamplesPerSec: 16_000,
        nAvgBytesPerSec: 32_000,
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
    if opened == 0 {
        let _ = unsafe { waveOutClose(handle) };
    }
}

#[cfg(windows)]
fn synthesize(
    engine: &windows::Media::SpeechSynthesis::SpeechSynthesizer,
    text: &str,
) -> Option<Wave> {
    use windows::core::HSTRING;
    use windows::Storage::Streams::DataReader;
    let stream = engine
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))
        .ok()?
        .join()
        .ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    parse_wav(bytes)
}

#[cfg(windows)]
fn parse_wav(bytes: Vec<u8>) -> Option<Wave> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12usize;
    let mut channels = 0u16;
    let mut rate = 0u32;
    let mut bits = 0u16;
    let mut pcm = Vec::new();
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]])
            as usize;
        let body = at + 8;
        let end = body.saturating_add(size).min(bytes.len());
        if id == b"fmt " && end - body >= 16 {
            let tag = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            if tag != 1 {
                return None;
            }
            channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            rate = u32::from_le_bytes([
                bytes[body + 4],
                bytes[body + 5],
                bytes[body + 6],
                bytes[body + 7],
            ]);
            bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
        } else if id == b"data" {
            pcm = bytes[body..end].to_vec();
        }
        at = end.saturating_add(size & 1);
    }
    if channels == 0 || rate == 0 || bits == 0 || pcm.is_empty() {
        return None;
    }
    Some(Wave {
        channels,
        rate,
        bits,
        pcm,
    })
}

#[cfg(windows)]
fn play(wave: &mut Wave, stale: &dyn Fn() -> bool) {
    use windows::core::PSTR;
    use windows::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
        waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_MAPPER,
    };
    let format = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: wave.channels,
        nSamplesPerSec: wave.rate,
        nAvgBytesPerSec: wave.rate * u32::from(wave.channels) * u32::from(wave.bits) / 8,
        nBlockAlign: wave.channels * wave.bits / 8,
        wBitsPerSample: wave.bits,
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
        lpData: PSTR(wave.pcm.as_mut_ptr()),
        dwBufferLength: wave.pcm.len() as u32,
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
        loop {
            let done = header.dwFlags & 1 != 0;
            if done {
                break;
            }
            if stale() {
                let _ = waveOutReset(handle);
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(40);
                while header.dwFlags & 1 == 0 && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let _ = waveOutUnprepareHeader(handle, &mut header, size);
        let _ = waveOutClose(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::split_sentences;

    #[test]
    fn sentences_split_for_short_first_audio() {
        assert_eq!(
            split_sentences("Done! The file is saved. Anything else?"),
            vec!["Done!", "The file is saved.", "Anything else?"]
        );
        assert_eq!(split_sentences("   "), Vec::<String>::new());
        assert_eq!(split_sentences("one line"), vec!["one line"]);
    }

    #[test]
    fn long_text_is_cut_into_bounded_chunks() {
        let long = "word ".repeat(120);
        let parts = split_sentences(&long);
        assert!(parts.len() > 1);
        for part in parts {
            assert!(part.chars().count() <= 180);
        }
    }
}

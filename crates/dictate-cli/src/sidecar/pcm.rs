// SPDX-License-Identifier: AGPL-3.0-only
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;

pub fn encode_pcm16(samples: &[f32]) -> String {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    BASE64.encode(bytes)
}

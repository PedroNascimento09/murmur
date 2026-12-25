// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(crate) fn parse_nvidia(text: &str) -> Vec<Accelerator> {
    text.lines()
        .filter_map(|line| {
            let (name, memory) = line.split_once(',')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let mib: u64 = memory.trim().parse().ok()?;
            Some(Accelerator {
                family: Family::Cuda,
                name: name.to_string(),
                memory_bytes: mib * 1024 * 1024,
                usable: true,
            })
        })
        .collect()
}

pub(crate) fn parse_rocm(text: &str) -> Vec<Accelerator> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            let card = fields.next()?;
            if !card.starts_with("card") {
                return None;
            }
            let memory = fields
                .filter_map(|field| field.parse::<u64>().ok())
                .find(|bytes| *bytes >= 1_000_000)?;
            Some(Accelerator {
                family: Family::Rocm,
                name: format!("the ROCm device {card}"),
                memory_bytes: memory,
                usable: true,
            })
        })
        .collect()
}

pub(crate) fn parse_controllers(text: &str) -> Vec<Accelerator> {
    text.lines()
        .filter_map(|line| {
            let (name, memory) = line.trim().split_once('|')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            Some(Accelerator {
                family: family_from_name(name)?,
                name: name.to_string(),
                memory_bytes: memory.trim().parse().unwrap_or(0),
                usable: false,
            })
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn parse_lspci(text: &str) -> Vec<Accelerator> {
    text.lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("vga compatible controller")
                || lower.contains("3d controller")
                || lower.contains("display controller")
        })
        .filter_map(|line| {
            let name = line.split_once(": ").map(|(_, rest)| rest).unwrap_or(line);
            Some(Accelerator {
                family: family_from_name(name)?,
                name: name.trim().to_string(),
                memory_bytes: 0,
                usable: false,
            })
        })
        .collect()
}

pub(crate) fn deduplicate(accelerators: &mut Vec<Accelerator>) {
    let mut kept: Vec<Accelerator> = Vec::new();
    for card in accelerators.drain(..) {
        let known = kept.iter().any(|other| {
            other.family == card.family
                && (other.name == card.name
                    || other.name.contains(&card.name)
                    || card.name.contains(&other.name))
        });
        if !known {
            kept.push(card);
        }
    }
    *accelerators = kept;
}

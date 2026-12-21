// SPDX-License-Identifier: AGPL-3.0-only
use crate::devices::{self, memory_label, Accelerator, Family, Report};

pub const BACKENDS: [&str; 4] = ["cuda", "directml", "vulkan", "cpu"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supports {
    pub cuda: bool,
    pub directml: bool,
    pub vulkan: bool,
}

pub const fn built() -> Supports {
    Supports {
        cuda: cfg!(feature = "gpu-cuda"),
        directml: cfg!(feature = "gpu-directml"),
        vulkan: cfg!(feature = "gpu-vulkan"),
    }
}

impl Supports {
    fn has(self, backend: &str) -> bool {
        match backend {
            "cuda" => self.cuda,
            "directml" => self.directml,
            "vulkan" => self.vulkan,
            "cpu" => true,
            _ => false,
        }
    }

    fn named(self) -> String {
        let built: Vec<&str> = BACKENDS
            .iter()
            .copied()
            .filter(|backend| self.has(backend) && *backend != "cpu")
            .collect();
        if built.is_empty() {
            "no graphic backend".to_string()
        } else {
            built.join(", ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub backend: &'static str,
    pub reason: String,
}

pub fn check(value: &str) -> Result<String, String> {
    let wanted = value.trim().to_ascii_lowercase();
    if BACKENDS.contains(&wanted.as_str()) || wanted == "auto" {
        Ok(wanted)
    } else {
        Err(format!(
            "{wanted} is not an inference backend; pick auto, cuda, directml, vulkan or cpu"
        ))
    }
}

fn backend_from_id(id: &str) -> Option<&'static str> {
    BACKENDS.iter().copied().find(|backend| *backend == id)
}

fn accelerator(report: &Report, family: Family, usable: bool) -> Option<&Accelerator> {
    report
        .accelerators
        .iter()
        .filter(|card| card.family == family && card.usable == usable)
        .max_by_key(|card| card.memory_bytes)
}

fn any_card(report: &Report) -> Option<&Accelerator> {
    let families = [Family::Cuda, Family::Rocm, Family::Vulkan, Family::Metal];
    let usable = families
        .iter()
        .filter_map(|family| accelerator(report, *family, true))
        .max_by_key(|card| card.memory_bytes);
    usable.or_else(|| {
        families
            .iter()
            .filter_map(|family| accelerator(report, *family, false))
            .max_by_key(|card| card.memory_bytes)
    })
}

fn with_card(stt: &str, backend: &str, card: &Accelerator) -> Choice {
    Choice {
        backend: backend_from_id(backend).unwrap_or("cpu"),
        reason: format!(
            "{stt} runs on {}, {} through {backend}",
            card.name,
            memory_label(card.memory_bytes)
        ),
    }
}

fn on_processor(stt: &str, reason: String) -> Choice {
    Choice {
        backend: "cpu",
        reason: format!("{stt} stays on the processor: {reason}"),
    }
}

fn for_backend(stt: &str, backend: &str, report: &Report, supports: Supports) -> Choice {
    if !supports.has(backend) {
        return on_processor(
            stt,
            format!(
                "this build was compiled with {} and cannot ask for {backend}",
                supports.named()
            ),
        );
    }
    if backend == "cuda" {
        if let Some(card) = accelerator(report, Family::Cuda, true) {
            return with_card(stt, backend, card);
        }
        if let Some(card) = accelerator(report, Family::Cuda, false) {
            return on_processor(
                stt,
                format!(
                    "{} is present but its driver does not report it usable",
                    card.name
                ),
            );
        }
        return on_processor(stt, "no NVIDIA card was found on this machine".to_string());
    }
    match any_card(report) {
        Some(card) => with_card(stt, backend, card),
        None => on_processor(
            stt,
            "no graphics card was found on this machine".to_string(),
        ),
    }
}

pub fn choose(stt: &str, report: &Report, wanted: Option<&str>, supports: Supports) -> Choice {
    let asked = wanted
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("auto")
        .to_ascii_lowercase();
    if asked == "auto" {
        if let Some(card) = accelerator(report, Family::Cuda, true) {
            if supports.cuda {
                return with_card(stt, "cuda", card);
            }
        }
        if let Some(card) = any_card(report) {
            let backend = if supports.directml {
                "directml"
            } else if supports.vulkan {
                "vulkan"
            } else {
                return on_processor(
                    stt,
                    format!(
                        "{} is present and this build was compiled with {}",
                        card.name,
                        supports.named()
                    ),
                );
            };
            return for_backend(stt, backend, report, supports);
        }
        return on_processor(
            stt,
            "no graphics card was found on this machine".to_string(),
        );
    }
    if asked == "cpu" {
        return Choice {
            backend: "cpu",
            reason: format!("the setting keeps {stt} on the processor"),
        };
    }
    match backend_from_id(&asked) {
        Some(backend) => for_backend(stt, backend, report, supports),
        None => on_processor(stt, format!("{asked} is not an inference backend")),
    }
}

pub fn configure(stt: &str) -> Result<Choice, String> {
    crate::config::check_stt(stt)?;
    crate::vad::configure()?;
    let stored = crate::config::load();
    let asked = if stored.compute == "cpu" {
        "cpu".to_string()
    } else {
        stored.inference.clone()
    };
    let choice = choose(stt, &devices::detect(), Some(&asked), built());
    let before = std::env::var("DICTATE_CASCADE_DEVICE").ok();
    std::env::set_var("DICTATE_CASCADE_DEVICE", choice.backend);
    if before.as_deref() != Some(choice.backend) {
        println!(
            "inference: {} for {stt} because {}",
            choice.backend, choice.reason
        );
    }
    Ok(choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Supports = Supports {
        cuda: true,
        directml: true,
        vulkan: true,
    };

    const NONE: Supports = Supports {
        cuda: false,
        directml: false,
        vulkan: false,
    };

    fn report(accelerators: Vec<Accelerator>) -> Report {
        Report {
            accelerators,
            cores: 8,
            memory_bytes: 16 * 1024 * 1024 * 1024,
        }
    }

    fn nvidia() -> Report {
        report(vec![Accelerator {
            family: Family::Cuda,
            name: "NVIDIA GeForce RTX 3060".to_string(),
            memory_bytes: 12 * 1024 * 1024 * 1024,
            usable: true,
        }])
    }

    fn nvidia_without_a_runtime() -> Report {
        report(vec![Accelerator {
            family: Family::Cuda,
            name: "NVIDIA GeForce RTX 3060".to_string(),
            memory_bytes: 0,
            usable: false,
        }])
    }

    fn radeon() -> Report {
        report(vec![Accelerator {
            family: Family::Rocm,
            name: "AMD Radeon RX 6600".to_string(),
            memory_bytes: 8 * 1024 * 1024 * 1024,
            usable: true,
        }])
    }

    #[test]
    fn an_nvidia_card_asks_for_cuda() {
        let choice = choose("parakeet", &nvidia(), None, ALL);
        assert_eq!(choice.backend, "cuda");
        assert!(
            choice.reason.contains("NVIDIA GeForce RTX 3060"),
            "{}",
            choice.reason
        );
        assert!(choice.reason.contains("12.0 GB"), "{}", choice.reason);
    }

    #[test]
    fn a_radeon_asks_for_directml_then_vulkan() {
        assert_eq!(choose("parakeet", &radeon(), None, ALL).backend, "directml");
        let vulkan_only = Supports {
            cuda: true,
            directml: false,
            vulkan: true,
        };
        let choice = choose("parakeet", &radeon(), None, vulkan_only);
        assert_eq!(choice.backend, "vulkan");
        assert!(
            choice.reason.contains("AMD Radeon RX 6600"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn a_machine_without_a_card_stays_on_the_processor() {
        let choice = choose("whisper", &report(Vec::new()), None, ALL);
        assert_eq!(choice.backend, "cpu");
        assert!(
            choice.reason.contains("no graphics card"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn a_vendor_nobody_knows_is_not_a_card() {
        let unknown = crate::devices::parse_controllers_for_test("Some Accelerator 9000|0");
        let choice = choose("parakeet", &report(unknown), None, ALL);
        assert_eq!(choice.backend, "cpu");
        assert!(
            choice.reason.contains("no graphics card"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn a_card_whose_driver_says_nothing_about_cuda_falls_back() {
        let choice = choose("parakeet", &nvidia_without_a_runtime(), Some("cuda"), ALL);
        assert_eq!(choice.backend, "cpu");
        assert!(
            choice.reason.contains("does not report it usable"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn a_build_without_gpu_features_says_so_instead_of_asking() {
        let choice = choose("parakeet", &nvidia(), None, NONE);
        assert_eq!(choice.backend, "cpu");
        assert!(choice.reason.contains("this build"), "{}", choice.reason);
        assert!(
            choice.reason.contains("no graphic backend"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn the_default_build_is_the_processor() {
        #[cfg(not(feature = "gpu-cuda"))]
        assert!(!built().cuda);
        #[cfg(not(feature = "gpu-directml"))]
        assert!(!built().directml);
        #[cfg(not(feature = "gpu-vulkan"))]
        assert!(!built().vulkan);
    }

    #[test]
    fn the_setting_for_the_processor_wins_over_a_card() {
        let choice = choose("parakeet", &nvidia(), Some("cpu"), ALL);
        assert_eq!(choice.backend, "cpu");
        assert!(choice.reason.contains("the setting"), "{}", choice.reason);
    }

    #[test]
    fn the_setting_for_cuda_is_honoured_on_an_nvidia_machine() {
        let choice = choose("whisper", &nvidia(), Some("cuda"), ALL);
        assert_eq!(choice.backend, "cuda");
    }

    #[test]
    fn the_setting_for_cuda_on_a_radeon_says_why_not() {
        let choice = choose("whisper", &radeon(), Some("cuda"), ALL);
        assert_eq!(choice.backend, "cpu");
        assert!(
            choice.reason.contains("no NVIDIA card"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn the_setting_for_a_backend_this_build_lacks_is_explained() {
        let no_vulkan = Supports {
            cuda: true,
            directml: true,
            vulkan: false,
        };
        let choice = choose("parakeet", &radeon(), Some("vulkan"), no_vulkan);
        assert_eq!(choice.backend, "cpu");
        assert!(
            choice.reason.contains("cannot ask for vulkan"),
            "{}",
            choice.reason
        );
    }

    #[test]
    fn the_setting_only_accepts_a_backend_that_exists() {
        for backend in ["auto", "cuda", "directml", "vulkan", "cpu"] {
            assert_eq!(check(backend).unwrap(), backend);
        }
        assert_eq!(check("  CUDA ").unwrap(), "cuda");
        assert!(check("rocm").is_err());
        assert!(check("").is_err());
    }
}

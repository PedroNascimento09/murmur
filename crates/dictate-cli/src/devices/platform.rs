// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[cfg(windows)]
pub(crate) fn platform_cards() -> Vec<Accelerator> {
    parse_controllers(
        &run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_VideoController | ForEach-Object { \"$($_.Name)|$($_.AdapterRAM)\" }",
            ],
        )
        .unwrap_or_default(),
    )
}

#[cfg(target_os = "macos")]
pub(crate) fn platform_cards() -> Vec<Accelerator> {
    vec![Accelerator {
        family: Family::Metal,
        name: "Apple Metal".to_string(),
        memory_bytes: system_memory_bytes(),
        usable: true,
    }]
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn platform_cards() -> Vec<Accelerator> {
    parse_lspci(&run("lspci", &[]).unwrap_or_default())
}

pub(crate) fn vulkan_present() -> bool {
    #[cfg(windows)]
    {
        Path::new("C:/Windows/System32/vulkan-1.dll").is_file()
    }
    #[cfg(not(windows))]
    {
        Path::new("/usr/share/vulkan/icd.d").is_dir()
    }
}

pub(crate) fn system_memory_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        text.lines()
            .find_map(|line| {
                let value = line.strip_prefix("MemTotal:")?;
                let kilobytes: u64 = value.trim().split_whitespace().next()?.parse().ok()?;
                Some(kilobytes * 1024)
            })
            .unwrap_or(0)
    }
    #[cfg(target_os = "macos")]
    {
        run("sysctl", &["-n", "hw.memsize"])
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }
    #[cfg(windows)]
    {
        run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
            ],
        )
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
    }
}

//! GPUs the OS exposes without a vendor library (NVIDIA goes through NVML in
//! `monitor`):
//! - Linux: AMD (amdgpu) through sysfs: busy %, VRAM, temperature, power, fan.
//! - macOS: Apple Silicon, Intel and AMD through the IOAccelerator registry
//!   (`ioreg`), which reports utilization without admin rights.
//!
//! Parsers are plain functions so they are tested on every OS.

use crate::monitor::Gpu;

/// Other GPUs than NVIDIA. Empty when the OS shows none.
pub fn gpus() -> Vec<Gpu> {
    #[cfg(target_os = "linux")]
    return linux::gpus();
    #[cfg(target_os = "macos")]
    return crate::run("ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"])
        .map(|s| parse_ioreg(&s))
        .unwrap_or_default();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    Vec::new()
}

/// Parses `ioreg -r -d 1 -c IOAccelerator`. One entry per accelerator that
/// reports "Device Utilization %".
pub fn parse_ioreg(s: &str) -> Vec<Gpu> {
    s.split("+-o ")
        .filter_map(|block| {
            let usage = ioreg_num(block, "\"Device Utilization %\"=")?;
            let mem_used = ioreg_num(block, "\"In use system memory\"=")
                .or_else(|| ioreg_num(block, "\"vramUsedBytes\"="));
            let name = ioreg_str(block, "\"model\" = ")
                .or_else(|| {
                    // "+-o AGXAcceleratorG13X  <class ..." -> class name.
                    block.split_whitespace().next().map(str::to_string)
                })
                .unwrap_or_else(|| "GPU".into());
            Some(Gpu {
                name,
                usage: Some(usage.min(100) as u32),
                mem_used,
                ..Gpu::default()
            })
        })
        .collect()
}

fn ioreg_num(block: &str, key: &str) -> Option<u64> {
    let rest = block.split(key).nth(1)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn ioreg_str(block: &str, key: &str) -> Option<String> {
    let rest = block.split(key).nth(1)?.trim_start();
    // Value is either "text" or <"text"> (data); take the first quoted run.
    let start = rest.find('"')? + 1;
    let len = rest[start..].find('"')?;
    let v = rest[start..start + len].trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// Reads an integer from a sysfs-style file body.
pub fn parse_sysfs_num(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn num(p: &Path) -> Option<u64> {
        parse_sysfs_num(&fs::read_to_string(p).ok()?)
    }

    pub fn gpus() -> Vec<Gpu> {
        let Ok(dir) = fs::read_dir("/sys/class/drm") else {
            return Vec::new();
        };
        let mut cards: Vec<_> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("card") && !n.contains('-'))
            })
            .collect();
        cards.sort();
        cards
            .iter()
            .filter_map(|card| {
                let dev = card.join("device");
                // Only amdgpu exposes a busy percentage here.
                let usage = num(&dev.join("gpu_busy_percent"))?;
                let hwmon = fs::read_dir(dev.join("hwmon"))
                    .ok()
                    .and_then(|mut d| d.next())
                    .and_then(|e| e.ok())
                    .map(|e| e.path());
                let hw = |f: &str| hwmon.as_ref().and_then(|h| num(&h.join(f)));
                let fan = match (hw("fan1_input"), hw("fan1_max")) {
                    (Some(rpm), Some(max)) if max > 0 => Some((rpm * 100 / max).min(100) as u32),
                    _ => None,
                };
                let name = fs::read_to_string(dev.join("product_name"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "AMD GPU".into());
                Some(Gpu {
                    name,
                    usage: Some(usage.min(100) as u32),
                    mem_used: num(&dev.join("mem_info_vram_used")),
                    mem_total: num(&dev.join("mem_info_vram_total")),
                    // millidegrees C
                    temp_c: hw("temp1_input").map(|m| (m / 1000) as u32),
                    // microwatts
                    power_w: hw("power1_average")
                        .or_else(|| hw("power1_input"))
                        .map(|uw| uw as f32 / 1e6),
                    fan,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioreg_apple_silicon() {
        let s = r#"+-o AGXAcceleratorG13X  <class AGXAcceleratorG13X, id 0x1000004a1, registered, matched, active, busy 0 (0 ms), retain 50>
    {
      "IOClass" = "AGXAcceleratorG13X"
      "model" = "Apple M1"
      "PerformanceStatistics" = {"In use system memory"=412876800,"Renderer Utilization %"=7,"Device Utilization %"=9,"Tiler Utilization %"=3}
    }
"#;
        let g = parse_ioreg(s);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "Apple M1");
        assert_eq!(g[0].usage, Some(9));
        assert_eq!(g[0].mem_used, Some(412876800));
    }

    #[test]
    fn ioreg_without_model_or_stats() {
        let s = "+-o IntelAccelerator  <class IntelAccelerator>\n  {\n  \"PerformanceStatistics\" = {\"Device Utilization %\"=150}\n  }\n+-o Other <class Other>\n  {\n  }\n";
        let g = parse_ioreg(s);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "IntelAccelerator");
        assert_eq!(g[0].usage, Some(100));
        assert_eq!(g[0].mem_used, None);
        assert!(parse_ioreg("").is_empty());
    }

    #[test]
    fn sysfs() {
        assert_eq!(parse_sysfs_num("42\n"), Some(42));
        assert_eq!(parse_sysfs_num("x"), None);
    }
}

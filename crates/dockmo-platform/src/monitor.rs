//! System stats: CPU, memory, disks, network, GPU (NVIDIA via NVML when the
//! driver is installed, AMD/Apple/Intel via `gpu`), temperatures and uptime. Sampling only happens when
//! a phone is watching a widget that needs it.

use serde::Serialize;
use std::time::Instant;
use sysinfo::{Components, Disks, Networks, System};

#[derive(Serialize, Clone, Debug, Default)]
pub struct Cpu {
    /// 0..100
    pub usage: f32,
    pub cores: Vec<f32>,
    pub mhz: u64,
    pub name: String,
    pub temp_c: Option<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Ram {
    pub used: u64,
    pub total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Disk {
    pub name: String,
    pub mount: String,
    pub used: u64,
    pub total: u64,
    pub read_bps: u64,
    pub write_bps: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Net {
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub rx_total: u64,
    pub tx_total: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    pub usage: Option<u32>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
    pub temp_c: Option<u32>,
    pub power_w: Option<f32>,
    pub fan: Option<u32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct SystemInfo {
    pub hostname: String,
    pub os: String,
    pub uptime_s: u64,
    pub load: [f64; 3],
}

pub struct Monitor {
    sys: Option<System>,
    nets: Option<Networks>,
    disks: Option<Disks>,
    comps: Option<Components>,
    nvml: Option<nvml_wrapper::Nvml>,
    nvml_tried: bool,
    last_net: Instant,
    last_disk: Instant,
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Virtual interfaces that would double-count traffic.
fn skip_iface(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "lo"
        || n.starts_with("lo0")
        || n.starts_with("docker")
        || n.starts_with("veth")
        || n.starts_with("br-")
        || n.starts_with("vmnet")
        || n.starts_with("utun")
        || n.starts_with("awdl")
        || n.starts_with("llw")
        || n.contains("loopback")
}

impl Monitor {
    pub fn new() -> Self {
        let mut sys = System::new().ok();
        if let Some(s) = sys.as_mut() {
            s.refresh_cpu_all();
        }
        Self {
            sys,
            nets: Networks::new_with_refreshed_list().ok(),
            disks: Disks::new_with_refreshed_list().ok(),
            comps: None,
            nvml: None,
            nvml_tried: false,
            last_net: Instant::now(),
            last_disk: Instant::now(),
        }
    }

    pub fn cpu(&mut self) -> Cpu {
        let temp_c = self.cpu_temp();
        let Some(sys) = self.sys.as_mut() else {
            return Cpu::default();
        };
        sys.refresh_cpu_all();
        let cpus = sys.cpus();
        let cores: Vec<f32> = cpus.iter().map(|c| c.usage()).collect();
        Cpu {
            usage: if cores.is_empty() {
                0.0
            } else {
                cores.iter().sum::<f32>() / cores.len() as f32
            },
            cores,
            mhz: cpus.first().map(|c| c.frequency()).unwrap_or(0),
            name: cpus
                .first()
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_default(),
            temp_c,
        }
    }

    fn cpu_temp(&mut self) -> Option<f32> {
        if self.comps.is_none() {
            self.comps = Components::new_with_refreshed_list().ok();
        }
        let comps = self.comps.as_mut()?;
        comps.refresh(false);
        let mut best: Option<f32> = None;
        for c in comps.iter() {
            let l = c.label().to_ascii_lowercase();
            if l.contains("cpu")
                || l.contains("package")
                || l.contains("tctl")
                || l.contains("core")
                || l.contains("soc")
            {
                if let Some(t) = c.temperature().filter(|t| t.is_finite() && *t > 0.0) {
                    best = Some(best.map_or(t, |b: f32| b.max(t)));
                }
            }
        }
        best
    }

    pub fn ram(&mut self) -> Ram {
        let Some(sys) = self.sys.as_mut() else {
            return Ram::default();
        };
        sys.refresh_memory();
        Ram {
            used: sys.used_memory(),
            total: sys.total_memory(),
            swap_used: sys.used_swap(),
            swap_total: sys.total_swap(),
        }
    }

    pub fn disks(&mut self) -> Vec<Disk> {
        let dt = self.last_disk.elapsed().as_secs_f64().max(0.001);
        self.last_disk = Instant::now();
        let Some(disks) = self.disks.as_mut() else {
            return Vec::new();
        };
        disks.refresh(true);
        let mut seen = std::collections::HashSet::new();
        disks
            .iter()
            .filter(|d| d.total_space() > 0)
            .filter(|d| {
                let m = d.mount_point().to_string_lossy();
                !(m.starts_with("/snap")
                    || m.starts_with("/boot/efi")
                    || m.starts_with("/System/Volumes/") && !m.ends_with("/Data"))
            })
            .filter(|d| {
                // Unix: the same device can be mounted twice, so dedupe by device + size.
                // Windows: the name is the volume label, which two drives can share,
                // and each drive letter is its own volume, so dedupe by drive letter.
                let key = if cfg!(windows) {
                    d.mount_point().to_string_lossy().to_uppercase()
                } else {
                    d.name().to_string_lossy().to_string() + &d.total_space().to_string()
                };
                seen.insert(key)
            })
            .map(|d| {
                let u = d.usage();
                Disk {
                    name: d.name().to_string_lossy().to_string(),
                    mount: d.mount_point().to_string_lossy().to_string(),
                    used: d.total_space().saturating_sub(d.available_space()),
                    total: d.total_space(),
                    read_bps: (u.read_bytes as f64 / dt) as u64,
                    write_bps: (u.written_bytes as f64 / dt) as u64,
                }
            })
            .collect()
    }

    pub fn net(&mut self) -> Net {
        let dt = self.last_net.elapsed().as_secs_f64().max(0.001);
        self.last_net = Instant::now();
        let mut n = Net::default();
        let Some(nets) = self.nets.as_mut() else {
            return n;
        };
        nets.refresh(true);
        let (mut rx, mut tx) = (0u64, 0u64);
        for (name, d) in nets.iter() {
            if skip_iface(&name.to_string_lossy()) {
                continue;
            }
            rx += d.received();
            tx += d.transmitted();
            n.rx_total += d.total_received();
            n.tx_total += d.total_transmitted();
        }
        n.rx_bps = (rx as f64 / dt) as u64;
        n.tx_bps = (tx as f64 / dt) as u64;
        n
    }

    pub fn gpus(&mut self) -> Vec<Gpu> {
        if !self.nvml_tried {
            self.nvml_tried = true;
            // Loads the NVIDIA driver library at runtime if present; no NVIDIA
            // dependency otherwise.
            self.nvml = nvml_wrapper::Nvml::init().ok();
        }
        let mut out = crate::gpu::gpus();
        let Some(nvml) = &self.nvml else {
            return out;
        };
        let count = nvml.device_count().unwrap_or(0);
        let nv: Vec<Gpu> = (0..count)
            .filter_map(|i| nvml.device_by_index(i).ok())
            .map(|d| {
                let mem = d.memory_info().ok();
                Gpu {
                    name: d.name().unwrap_or_default(),
                    usage: d.utilization_rates().ok().map(|u| u.gpu),
                    mem_used: mem.as_ref().map(|m| m.used),
                    mem_total: mem.as_ref().map(|m| m.total),
                    temp_c: d
                        .temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu)
                        .ok(),
                    power_w: d.power_usage().ok().map(|mw| mw as f32 / 1000.0),
                    fan: d.fan_speed(0).ok(),
                }
            })
            .collect();
        out.splice(0..0, nv);
        out
    }

    pub fn system(&self) -> SystemInfo {
        let load = System::load_average()
            .map(|l| [l.one, l.five, l.fifteen])
            .unwrap_or_default();
        SystemInfo {
            hostname: System::host_name().unwrap_or_default(),
            os: System::long_os_version().unwrap_or_default(),
            uptime_s: System::uptime().unwrap_or_default(),
            load,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_without_panicking() {
        let mut m = Monitor::new();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let c = m.cpu();
        assert!(c.usage >= 0.0 && c.usage <= 100.0 + f32::EPSILON);
        assert!(!c.cores.is_empty());
        let r = m.ram();
        assert!(r.total > 0 && r.used <= r.total);
        let _ = m.disks();
        let _ = m.net();
        let _ = m.gpus();
        assert!(m.system().uptime_s > 0);
    }

    #[test]
    fn skips_virtual_interfaces() {
        assert!(skip_iface("lo"));
        assert!(skip_iface("docker0"));
        assert!(skip_iface("veth12ab"));
        assert!(!skip_iface("eth0"));
        assert!(!skip_iface("en0"));
        assert!(!skip_iface("Wi-Fi"));
    }
}

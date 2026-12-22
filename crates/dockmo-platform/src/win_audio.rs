//! Windows Core Audio: per-app sessions (volume, mute, peak), output and
//! input devices, microphone, and switching the default device.

use crate::audio::{AppStream, Device, Devices, Levels, Mic};
use std::collections::BTreeMap;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateExpired, EDataFlow,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe {
        // Already initialised on this thread is fine (S_FALSE / RPC_E_CHANGED_MODE).
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
    }
}

fn default_device(flow: EDataFlow) -> Option<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(flow, eConsole).ok() }
}

fn device_id(d: &IMMDevice) -> Option<String> {
    unsafe {
        let p = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn device_name(d: &IMMDevice) -> String {
    unsafe {
        d.OpenPropertyStore(STGM_READ)
            .and_then(|ps| ps.GetValue(&PKEY_Device_FriendlyName))
            .map(|v| v.to_string())
            .unwrap_or_default()
    }
}

/// One entry per audio session on the default output.
struct Session {
    pid: u32,
    system: bool,
    name: String,
    ctl: IAudioSessionControl2,
}

fn sessions() -> Vec<Session> {
    let mut out = Vec::new();
    let Some(dev) = default_device(eRender) else {
        return out;
    };
    unsafe {
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return out;
        };
        let Ok(en) = mgr.GetSessionEnumerator() else {
            return out;
        };
        let n = en.GetCount().unwrap_or(0);
        for i in 0..n {
            let Ok(c) = en.GetSession(i) else { continue };
            let Ok(c2) = c.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if c2.GetState().ok() == Some(AudioSessionStateExpired) {
                continue;
            }
            let pid = c2.GetProcessId().unwrap_or(0);
            let system = c2.IsSystemSoundsSession() == S_OK;
            let name = c2
                .GetDisplayName()
                .ok()
                .and_then(|p| {
                    let s = p.to_string().ok();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                })
                .filter(|s| !s.is_empty() && !s.starts_with('@'))
                .unwrap_or_default();
            out.push(Session {
                pid,
                system,
                name,
                ctl: c2,
            });
        }
    }
    out
}

fn process_names(pids: &[u32]) -> BTreeMap<u32, String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else {
        return BTreeMap::new();
    };
    let ps: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&ps),
        true,
        ProcessRefreshKind::nothing(),
    );
    pids.iter()
        .filter_map(|p| {
            let n = sys.process(Pid::from_u32(*p))?.name().to_string_lossy();
            Some((*p, n.trim_end_matches(".exe").to_string()))
        })
        .collect()
}

/// Apps by process; several sessions of one process are shown as one row.
pub fn apps() -> Vec<AppStream> {
    let ss = sessions();
    let names = process_names(&ss.iter().map(|s| s.pid).collect::<Vec<_>>());
    let mut by_pid: BTreeMap<u32, AppStream> = BTreeMap::new();
    for s in ss {
        let Ok(vol) = s.ctl.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        let (level, muted) = unsafe {
            (
                vol.GetMasterVolume().unwrap_or(1.0),
                vol.GetMute().map(|b| b.as_bool()).unwrap_or(false),
            )
        };
        let name = if s.system {
            "System sounds".to_string()
        } else if !s.name.is_empty() {
            s.name
        } else {
            names
                .get(&s.pid)
                .cloned()
                .unwrap_or_else(|| format!("PID {}", s.pid))
        };
        by_pid.entry(s.pid).or_insert(AppStream {
            id: s.pid.to_string(),
            name,
            pid: (!s.system).then_some(s.pid),
            level: (level * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
        });
    }
    by_pid.into_values().collect()
}

pub fn set_app(id: &str, level: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    let pid: u32 = id.parse().map_err(|_| "bad id")?;
    let mut hit = false;
    for s in sessions().into_iter().filter(|s| s.pid == pid) {
        let vol = s
            .ctl
            .cast::<ISimpleAudioVolume>()
            .map_err(|e| e.to_string())?;
        unsafe {
            if let Some(l) = level {
                vol.SetMasterVolume(l as f32 / 100.0, std::ptr::null())
                    .map_err(|e| e.to_string())?;
            }
            if let Some(m) = muted {
                vol.SetMute(m, std::ptr::null())
                    .map_err(|e| e.to_string())?;
            }
        }
        hit = true;
    }
    if hit {
        Ok(())
    } else {
        Err("no such app".into())
    }
}

pub fn levels() -> Levels {
    let peak = |m: &IAudioMeterInformation| unsafe { m.GetPeakValue().ok() };
    let meter = |flow| {
        default_device(flow)
            .and_then(|d| unsafe { d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok() })
    };
    let mut apps = BTreeMap::new();
    for s in sessions() {
        if let Some(p) = s
            .ctl
            .cast::<IAudioMeterInformation>()
            .ok()
            .and_then(|m| peak(&m))
        {
            let e = apps.entry(s.pid.to_string()).or_insert(0.0f32);
            *e = e.max(p);
        }
    }
    Levels {
        out: meter(eRender).and_then(|m| peak(&m)),
        input: meter(eCapture).and_then(|m| peak(&m)),
        apps,
    }
}

fn list(flow: EDataFlow) -> Vec<Device> {
    let Some(en) = enumerator() else {
        return Vec::new();
    };
    let def = default_device(flow).and_then(|d| device_id(&d));
    let mut out = Vec::new();
    unsafe {
        let Ok(col) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        for i in 0..col.GetCount().unwrap_or(0) {
            let Ok(d) = col.Item(i) else { continue };
            let Some(id) = device_id(&d) else { continue };
            out.push(Device {
                default: def.as_deref() == Some(id.as_str()),
                name: device_name(&d),
                id,
            });
        }
    }
    out
}

pub fn devices() -> Devices {
    Devices {
        outputs: list(eRender),
        inputs: list(eCapture),
        can_switch: true,
    }
}

/// Undocumented but long-stable interface used by the Windows sound
/// settings to change the default device (Windows 7 and later). Only
/// `SetDefaultEndpoint` is called; the other slots keep the vtable order.
#[allow(non_snake_case)]
mod policy {
    use windows::core::{HRESULT, PCWSTR};
    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn GetMixFormat(&self, a: PCWSTR, b: *mut *mut core::ffi::c_void) -> HRESULT;
        fn GetDeviceFormat(&self, a: PCWSTR, b: i32, c: *mut *mut core::ffi::c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, a: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(
            &self,
            a: PCWSTR,
            b: *mut core::ffi::c_void,
            c: *mut core::ffi::c_void,
        ) -> HRESULT;
        fn GetProcessingPeriod(&self, a: PCWSTR, b: i32, c: *mut i64, d: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, a: PCWSTR, b: *mut i64) -> HRESULT;
        fn GetShareMode(&self, a: PCWSTR, b: *mut core::ffi::c_void) -> HRESULT;
        fn SetShareMode(&self, a: PCWSTR, b: *mut core::ffi::c_void) -> HRESULT;
        fn GetPropertyValue(
            &self,
            a: PCWSTR,
            b: *const core::ffi::c_void,
            c: *mut core::ffi::c_void,
        ) -> HRESULT;
        fn SetPropertyValue(
            &self,
            a: PCWSTR,
            b: *const core::ffi::c_void,
            c: *mut core::ffi::c_void,
        ) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
        fn SetEndpointVisibility(&self, a: PCWSTR, b: i32) -> HRESULT;
    }

    /// Makes `id` the default for every role.
    pub fn set_default_endpoint(pc: &IPolicyConfig, id: PCWSTR, role: i32) -> HRESULT {
        unsafe { pc.SetDefaultEndpoint(id, role) }
    }
}
use policy::IPolicyConfig;

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

pub fn set_default(id: &str) -> Result<(), String> {
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| e.to_string())?;
        for role in [eConsole, eMultimedia, eCommunications] {
            policy::set_default_endpoint(&pc, PCWSTR(wide.as_ptr()), role.0)
                .ok()
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn mic_endpoint() -> Option<IAudioEndpointVolume> {
    let d = default_device(eCapture)?;
    unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok() }
}

pub fn mic() -> Option<Mic> {
    let ep = mic_endpoint()?;
    unsafe {
        Some(Mic {
            level: ep
                .GetMasterVolumeLevelScalar()
                .ok()
                .map(|l| (l * 100.0).round().clamp(0.0, 100.0) as u8),
            muted: ep.GetMute().ok()?.as_bool(),
        })
    }
}

pub fn set_mic(level: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    let ep = mic_endpoint().ok_or("no microphone")?;
    unsafe {
        if let Some(l) = level {
            ep.SetMasterVolumeLevelScalar(l as f32 / 100.0, std::ptr::null())
                .map_err(|e| e.to_string())?;
        }
        if let Some(m) = muted {
            ep.SetMute(m, std::ptr::null()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

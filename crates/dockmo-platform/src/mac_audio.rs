//! macOS Core Audio (plain C API, no extra crates): list output and input
//! devices, change the default one, and read or set the default input's
//! volume and mute.

use crate::audio::{Device, Devices, Mic};
use std::ffi::c_void;

type ObjId = u32;
type OsStatus = i32;

#[repr(C)]
struct Addr {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        id: ObjId,
        addr: *const Addr,
        qual_size: u32,
        qual: *const c_void,
        out_size: *mut u32,
    ) -> OsStatus;
    fn AudioObjectGetPropertyData(
        id: ObjId,
        addr: *const Addr,
        qual_size: u32,
        qual: *const c_void,
        io_size: *mut u32,
        out: *mut c_void,
    ) -> OsStatus;
    fn AudioObjectSetPropertyData(
        id: ObjId,
        addr: *const Addr,
        qual_size: u32,
        qual: *const c_void,
        size: u32,
        data: *const c_void,
    ) -> OsStatus;
    fn AudioObjectHasProperty(id: ObjId, addr: *const Addr) -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringGetCString(s: *const c_void, buf: *mut u8, size: isize, enc: u32) -> u8;
    fn CFRelease(p: *const c_void);
}

const fn cc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const SYSTEM: ObjId = 1;
const DEVICES: u32 = cc(b"dev#");
const DEFAULT_OUT: u32 = cc(b"dOut");
const DEFAULT_IN: u32 = cc(b"dIn ");
const NAME: u32 = cc(b"lnam");
const STREAMS: u32 = cc(b"stm#");
const MUTE: u32 = cc(b"mute");
const VOLUME: u32 = cc(b"volm");
const GLOBAL: u32 = cc(b"glob");
const INPUT: u32 = cc(b"inpt");
const OUTPUT: u32 = cc(b"outp");
const UTF8: u32 = 0x0800_0100;

fn addr(selector: u32, scope: u32, element: u32) -> Addr {
    Addr {
        selector,
        scope,
        element,
    }
}

fn get<T: Copy + Default>(id: ObjId, a: &Addr) -> Option<T> {
    let mut v = T::default();
    let mut size = std::mem::size_of::<T>() as u32;
    let st = unsafe {
        AudioObjectGetPropertyData(
            id,
            a,
            0,
            std::ptr::null(),
            &mut size,
            &mut v as *mut T as *mut c_void,
        )
    };
    (st == 0).then_some(v)
}

fn set<T: Copy>(id: ObjId, a: &Addr, v: T) -> bool {
    unsafe {
        AudioObjectSetPropertyData(
            id,
            a,
            0,
            std::ptr::null(),
            std::mem::size_of::<T>() as u32,
            &v as *const T as *const c_void,
        ) == 0
    }
}

fn size_of_prop(id: ObjId, a: &Addr) -> u32 {
    let mut size = 0u32;
    let st = unsafe { AudioObjectGetPropertyDataSize(id, a, 0, std::ptr::null(), &mut size) };
    if st == 0 {
        size
    } else {
        0
    }
}

fn all_devices() -> Vec<ObjId> {
    let a = addr(DEVICES, GLOBAL, 0);
    let size = size_of_prop(SYSTEM, &a);
    let n = size as usize / std::mem::size_of::<ObjId>();
    let mut v = vec![0 as ObjId; n];
    let mut io = size;
    let st = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            &a,
            0,
            std::ptr::null(),
            &mut io,
            v.as_mut_ptr() as *mut c_void,
        )
    };
    if st != 0 {
        return Vec::new();
    }
    v.truncate(io as usize / std::mem::size_of::<ObjId>());
    v
}

fn name(id: ObjId) -> String {
    let Some(s) = get::<usize>(id, &addr(NAME, GLOBAL, 0)) else {
        return String::new();
    };
    let p = s as *const c_void;
    if p.is_null() {
        return String::new();
    }
    let mut buf = [0u8; 256];
    let ok = unsafe { CFStringGetCString(p, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
    unsafe { CFRelease(p) };
    if ok == 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn has_streams(id: ObjId, scope: u32) -> bool {
    size_of_prop(id, &addr(STREAMS, scope, 0)) > 0
}

fn list(scope: u32, default_sel: u32) -> Vec<Device> {
    let def = get::<ObjId>(SYSTEM, &addr(default_sel, GLOBAL, 0));
    all_devices()
        .into_iter()
        .filter(|d| has_streams(*d, scope))
        .map(|d| Device {
            id: d.to_string(),
            name: name(d),
            default: Some(d) == def,
        })
        .collect()
}

pub fn devices() -> Devices {
    Devices {
        outputs: list(OUTPUT, DEFAULT_OUT),
        inputs: list(INPUT, DEFAULT_IN),
        can_switch: true,
    }
}

pub fn set_default(id: &str, input: bool) -> Result<(), String> {
    let dev: ObjId = id.parse().map_err(|_| "bad id")?;
    let sel = if input { DEFAULT_IN } else { DEFAULT_OUT };
    if set(SYSTEM, &addr(sel, GLOBAL, 0), dev) {
        Ok(())
    } else {
        Err("Core Audio refused".into())
    }
}

/// The first element (main, then channel 1) that has the property.
fn element(dev: ObjId, sel: u32) -> Option<u32> {
    [0u32, 1]
        .into_iter()
        .find(|e| unsafe { AudioObjectHasProperty(dev, &addr(sel, INPUT, *e)) } != 0)
}

fn default_input() -> Option<ObjId> {
    get::<ObjId>(SYSTEM, &addr(DEFAULT_IN, GLOBAL, 0)).filter(|d| *d != 0)
}

pub fn mic() -> Option<Mic> {
    let dev = default_input()?;
    let level = element(dev, VOLUME)
        .and_then(|e| get::<f32>(dev, &addr(VOLUME, INPUT, e)))
        .map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8);
    let muted = element(dev, MUTE)
        .and_then(|e| get::<u32>(dev, &addr(MUTE, INPUT, e)))
        .map(|m| m != 0)
        // No mute control: treat volume 0 as muted.
        .unwrap_or(level == Some(0));
    Some(Mic { level, muted })
}

pub fn set_mic(level: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    let dev = default_input().ok_or("no microphone")?;
    if let Some(l) = level {
        let e = element(dev, VOLUME).ok_or("this microphone has no volume control")?;
        if !set(dev, &addr(VOLUME, INPUT, e), l as f32 / 100.0) {
            return Err("Core Audio refused".into());
        }
    }
    if let Some(m) = muted {
        let e = element(dev, MUTE).ok_or("this microphone has no mute control")?;
        if !set(dev, &addr(MUTE, INPUT, e), m as u32) {
            return Err("Core Audio refused".into());
        }
    }
    Ok(())
}

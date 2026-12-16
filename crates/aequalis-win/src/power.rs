//! Power scheme enumeration and switching (the "performance mode" backend).

use std::ptr;

use aequalis_ipc::PowerPlan;
use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL, WIN32_ERROR};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerEnumerate, PowerGetActiveScheme, PowerReadFriendlyName,
    PowerSetActiveScheme, ACCESS_SCHEME, SYSTEM_POWER_STATUS,
};

pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const OVERLAY_PERFORMANCE: GUID = GUID::from_u128(0xDED574B5_45A0_4F42_8737_46345C09C238);

type SetOverlayFn = unsafe extern "system" fn(GUID) -> u32;
type GetOverlayFn = unsafe extern "system" fn(*mut GUID) -> u32;

fn overlay_api() -> Option<(SetOverlayFn, GetOverlayFn)> {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    unsafe {
        let module = LoadLibraryW(w!("powrprof.dll")).ok()?;
        let set = GetProcAddress(module, s!("PowerSetActiveOverlayScheme"))?;
        let get = GetProcAddress(module, s!("PowerGetActualOverlayScheme"))?;
        Some((std::mem::transmute(set), std::mem::transmute(get)))
    }
}

pub fn overlay_performance_active() -> bool {
    let Some((_, get)) = overlay_api() else {
        return false;
    };
    let mut guid = GUID::zeroed();
    if unsafe { get(&mut guid) } != 0 {
        return false;
    }
    guid == OVERLAY_PERFORMANCE
}

pub fn set_overlay_performance(enabled: bool) -> Result<bool, String> {
    let Some((set, _)) = overlay_api() else {
        return Err("Power overlay API 不可用（需要 Windows 10 1709+）".to_string());
    };
    let target = if enabled {
        OVERLAY_PERFORMANCE
    } else {
        GUID::zeroed()
    };
    let code = unsafe { set(target) };
    if code != 0 {
        return Err(format!("PowerSetActiveOverlayScheme failed: {code}"));
    }
    Ok(enabled)
}

pub fn on_ac_power() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
        // 0 = offline (battery), 1 = online (AC), 255 = unknown.
        status.ACLineStatus != 0
    } else {
        true
    }
}

pub fn set_keep_awake(active: bool) {
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    let flags = if active {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}

fn guid_to_string(guid: &GUID) -> String {
    let d4 = guid.data4;
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.data1, guid.data2, guid.data3, d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
    )
}

fn enumerate() -> Vec<GUID> {
    let mut out = Vec::new();
    for index in 0..16u32 {
        let mut size = std::mem::size_of::<GUID>() as u32;
        let mut buffer = [0u8; 16];
        let code = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                index,
                Some(buffer.as_mut_ptr()),
                &mut size,
            )
        };
        if code != WIN32_ERROR(0) {
            break;
        }
        out.push(unsafe { ptr::read_unaligned(buffer.as_ptr() as *const GUID) });
    }
    out
}

fn friendly_name(guid: &GUID) -> Option<String> {
    let mut size = 0u32;
    let first = unsafe { PowerReadFriendlyName(None, Some(guid), None, None, None, &mut size) };
    if first != WIN32_ERROR(0) && first.0 != 234 {
        return None;
    }
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let second = unsafe {
        PowerReadFriendlyName(
            None,
            Some(guid),
            None,
            None,
            Some(buffer.as_mut_ptr()),
            &mut size,
        )
    };
    if second != WIN32_ERROR(0) {
        return None;
    }
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

pub fn active_guid() -> Option<String> {
    let mut pointer: *mut GUID = ptr::null_mut();
    let code = unsafe { PowerGetActiveScheme(None, &mut pointer) };
    if code != WIN32_ERROR(0) || pointer.is_null() {
        return None;
    }
    let guid = unsafe { ptr::read_unaligned(pointer) };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(pointer as _)));
    }
    Some(guid_to_string(&guid))
}

pub fn plans() -> Vec<PowerPlan> {
    let active = active_guid();
    enumerate()
        .into_iter()
        .map(|guid| {
            let id = guid_to_string(&guid);
            PowerPlan {
                active: active.as_deref() == Some(id.as_str()),
                name: friendly_name(&guid).unwrap_or_else(|| id.clone()),
                guid: id,
            }
        })
        .collect()
}

pub fn set_active(guid_text: &str) -> Result<(), String> {
    let target = enumerate()
        .into_iter()
        .find(|guid| guid_to_string(guid) == guid_text.to_ascii_lowercase())
        .ok_or_else(|| format!("未知电源计划 {guid_text}"))?;
    let code = unsafe { PowerSetActiveScheme(None, Some(&target)) };
    if code == WIN32_ERROR(0) {
        Ok(())
    } else {
        Err(format!("PowerSetActiveScheme failed: {}", code.0))
    }
}

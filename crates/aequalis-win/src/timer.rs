//! System timer resolution (100 ns units; 5000 = 0.5 ms).

use windows::Win32::Foundation::NTSTATUS;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetTimerResolution(desired: u32, set: u32, actual: *mut u32) -> NTSTATUS;
    fn NtQueryTimerResolution(maximum: *mut u32, minimum: *mut u32, current: *mut u32) -> NTSTATUS;
}

pub fn set_timer_resolution(enabled: bool) -> Result<(u32, u32), String> {
    let mut actual = 0u32;
    let status = unsafe { NtSetTimerResolution(5000, u32::from(enabled), &mut actual) };
    if status.0 < 0 {
        // STATUS_TIMER_RESOLUTION_NOT_SET is returned when clearing without a
        // prior request; that is already the desired "off" state.
        let not_set = status.0 == 0xC0000245u32 as i32;
        if enabled || !not_set {
            return Err(format!("NtSetTimerResolution failed: 0x{:08X}", status.0));
        }
    }
    Ok((actual, current_timer_resolution()))
}

pub fn current_timer_resolution() -> u32 {
    let mut maximum = 0u32;
    let mut minimum = 0u32;
    let mut current = 0u32;
    let status = unsafe { NtQueryTimerResolution(&mut maximum, &mut minimum, &mut current) };
    if status.0 < 0 {
        0
    } else {
        current
    }
}

//! Terminate, command line and product metadata for a single process.

use windows::core::PCWSTR;
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

use crate::read_priority;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn terminate_process(pid: u32, start_time: u64) -> Result<(), String> {
    read_priority(pid, start_time).map_err(|err| err.to_string())?;
    let handle = unsafe {
        OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|err| format!("OpenProcess({pid}): {err}"))?
    };
    let result = unsafe { TerminateProcess(handle, 1) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    result.map_err(|err| format!("TerminateProcess({pid}): {err}"))
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

pub fn command_line(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut needed = 0u32;
        let _ = NtQueryInformationProcess(
            handle,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if needed == 0 {
            let _ = CloseHandle(handle);
            return None;
        }
        let mut buffer = vec![0u8; needed as usize];
        let status = NtQueryInformationProcess(
            handle,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr() as *mut core::ffi::c_void,
            needed,
            &mut needed,
        );
        let _ = CloseHandle(handle);
        if status.0 < 0 {
            return None;
        }
        let text = &*(buffer.as_ptr() as *const UnicodeString);
        if text.buffer.is_null() || text.length == 0 {
            return None;
        }
        let units = std::slice::from_raw_parts(text.buffer, text.length as usize / 2);
        Some(String::from_utf16_lossy(units))
    }
}

fn image_path(handle: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

/// Company name from the file's version resource. Signed-publisher matching
/// via Authenticode is still a later step.
pub fn publisher(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let image = image_path(handle);
        let _ = CloseHandle(handle);
        let image = image?;
        let image_wide = wide(&image);

        let size = GetFileVersionInfoSizeW(PCWSTR(image_wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(
            PCWSTR(image_wide.as_ptr()),
            None,
            size,
            data.as_mut_ptr() as *mut core::ffi::c_void,
        )
        .ok()?;

        let mut translation: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut translation_len = 0u32;
        let translation_key = wide("\\VarFileInfo\\Translation");
        let mut language = 0x0409u16;
        let mut codepage = 0x04b0u16;
        if VerQueryValueW(
            data.as_ptr() as *const core::ffi::c_void,
            PCWSTR(translation_key.as_ptr()),
            &mut translation,
            &mut translation_len,
        )
        .as_bool()
            && translation_len >= 4
            && !translation.is_null()
        {
            let values = translation as *const u16;
            language = *values;
            codepage = *values.add(1);
        }

        let key = wide(&format!(
            "\\StringFileInfo\\{language:04x}{codepage:04x}\\CompanyName"
        ));
        let mut value: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut value_len = 0u32;
        if !VerQueryValueW(
            data.as_ptr() as *const core::ffi::c_void,
            PCWSTR(key.as_ptr()),
            &mut value,
            &mut value_len,
        )
        .as_bool()
            || value.is_null()
            || value_len == 0
        {
            return None;
        }
        let units = std::slice::from_raw_parts(value as *const u16, value_len as usize);
        let text: String = String::from_utf16_lossy(units)
            .trim_end_matches('\0')
            .to_string();
        (!text.is_empty()).then_some(text)
    }
}

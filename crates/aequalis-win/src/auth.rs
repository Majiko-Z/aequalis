//! Who is on the other end of the pipe?
//!
//! M2 ships a deliberately narrow check: the client must be our UI binary and,
//! when the service runs as a user, must belong to the same user. Signature
//! verification and a per-install token land with code signing.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsWellKnownSid, TokenElevation, TokenUser,
    WinLocalSystemSid, PSID, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClientIdentity {
    pub pid: u32,
    pub image: String,
    pub user_sid: Vec<u8>,
}

pub fn current_user_sid() -> Option<Vec<u8>> {
    let token = open_process_token(unsafe { GetCurrentProcess() })?;
    token_user_sid(token.0)
}

pub fn is_elevated() -> bool {
    let Some(token) = open_process_token(unsafe { GetCurrentProcess() }) else {
        return false;
    };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut needed = 0u32;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut needed,
        )
    }
    .is_ok()
        && elevation.TokenIsElevated != 0
}

pub fn client_identity(pipe: HANDLE) -> Result<ClientIdentity, String> {
    let mut pid = 0u32;
    unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }
        .map_err(|err| format!("GetNamedPipeClientProcessId: {err}"))?;

    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|err| format!("OpenProcess({pid}): {err}"))?;
    let process = Owned(process);

    let image = image_path(process.0).unwrap_or_default();
    let token =
        open_process_token(process.0).ok_or_else(|| "OpenProcessToken failed".to_string())?;
    let user_sid = token_user_sid(token.0).ok_or_else(|| "TokenUser failed".to_string())?;

    Ok(ClientIdentity {
        pid,
        image,
        user_sid,
    })
}

pub fn is_system_sid(sid: &[u8]) -> bool {
    if sid.is_empty() {
        return false;
    }
    unsafe { IsWellKnownSid(PSID(sid.as_ptr() as *mut c_void), WinLocalSystemSid).as_bool() }
}

pub fn same_sid(left: &[u8], right: &[u8]) -> bool {
    left == right
}

fn open_process_token(process: HANDLE) -> Option<Owned> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    Some(Owned(token))
}

fn token_user_sid(token: HANDLE) -> Option<Vec<u8>> {
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u8; needed as usize];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        )
    }
    .ok()?;

    let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let sid = user.User.Sid;
    if sid.0.is_null() {
        return None;
    }
    let length = unsafe { GetLengthSid(sid) } as usize;
    if length == 0 || length > 1024 {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(sid.0 as *const u8, length) }.to_vec())
}

fn image_path(process: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..len as usize]))
}

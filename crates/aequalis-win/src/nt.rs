//! Direct `NtQuerySystemInformation(SystemProcessInformation)` access.
//!
//! Toolhelp is convenient but can be restricted (and it costs one syscall per
//! process for the extra fields). One NtQuery call returns the full system
//! process table: threads, handles, working set, private bytes, I/O counters,
//! session, parent and creation time. This is the sampler's primary source.

use std::ffi::c_void;

const SYSTEM_PROCESS_INFORMATION_CLASS: u32 = 5;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

/// x64 layout of `SYSTEM_PROCESS_INFORMATION` up to the I/O counters. The
/// trailing `Threads[1]` array is not part of the header.
#[repr(C)]
#[derive(Clone, Copy)]
struct SystemProcessInformation {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name: UnicodeString,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
    handle_count: u32,
    session_id: u32,
    unique_process_key: usize,
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_page_count: usize,
    read_operation_count: i64,
    write_operation_count: i64,
    other_operation_count: i64,
    read_transfer_count: i64,
    write_transfer_count: i64,
    other_transfer_count: i64,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(
        class: u32,
        information: *mut c_void,
        length: u32,
        return_length: *mut u32,
    ) -> i32;
}

#[derive(Debug, Clone)]
pub struct NtProcess {
    pub pid: u32,
    pub parent_pid: u32,
    pub threads: u32,
    pub handles: u32,
    pub session: u32,
    pub create_time: u64,
    pub cpu_time_100ns: u64,
    pub working_set: u64,
    pub private_bytes: u64,
    pub io_read: u64,
    pub io_write: u64,
    pub name: String,
}

pub fn query_processes() -> Result<Vec<NtProcess>, String> {
    let mut size: usize = 1024 * 1024;
    for _ in 0..6 {
        let mut buffer = vec![0u8; size];
        let mut returned = 0u32;
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_PROCESS_INFORMATION_CLASS,
                buffer.as_mut_ptr() as *mut c_void,
                size as u32,
                &mut returned,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            size = (returned as usize).max(size * 2);
            continue;
        }
        if status != 0 {
            return Err(format!("NtQuerySystemInformation failed: 0x{status:08X}"));
        }
        return Ok(parse(&buffer));
    }
    Err("NtQuerySystemInformation: buffer size negotiation failed".to_string())
}

pub fn debug_probe() -> String {
    let size = 4 * 1024 * 1024;
    let mut buffer = vec![0u8; size];
    let mut returned = 0u32;
    let status = unsafe {
        NtQuerySystemInformation(
            SYSTEM_PROCESS_INFORMATION_CLASS,
            buffer.as_mut_ptr() as *mut c_void,
            size as u32,
            &mut returned,
        )
    };
    let mut count = 0usize;
    let mut offset = 0usize;
    while offset + 4 <= buffer.len() {
        count += 1;
        let next = u32::from_ne_bytes(buffer[offset..offset + 4].try_into().unwrap());
        if next == 0 {
            break;
        }
        offset += next as usize;
        if count > 5000 {
            break;
        }
    }
    format!(
        "status=0x{status:08X} returned={returned} chain={count} parsed={}",
        parse(&buffer).len()
    )
}

fn parse(buffer: &[u8]) -> Vec<NtProcess> {
    let mut result = Vec::with_capacity(256);
    let mut offset = 0usize;
    let header = std::mem::size_of::<SystemProcessInformation>();

    while offset + header <= buffer.len() {
        let entry = unsafe { &*(buffer.as_ptr().add(offset) as *const SystemProcessInformation) };

        let name = if entry.image_name.buffer.is_null() || entry.image_name.length == 0 {
            String::new()
        } else {
            let len = (entry.image_name.length / 2) as usize;
            let slice = unsafe { std::slice::from_raw_parts(entry.image_name.buffer, len) };
            String::from_utf16_lossy(slice)
        };

        result.push(NtProcess {
            pid: entry.unique_process_id as u32,
            parent_pid: entry.inherited_from_unique_process_id as u32,
            threads: entry.number_of_threads,
            handles: entry.handle_count,
            session: entry.session_id,
            create_time: entry.create_time as u64,
            cpu_time_100ns: (entry.kernel_time + entry.user_time) as u64,
            working_set: entry.working_set_size as u64,
            private_bytes: entry.private_page_count as u64,
            io_read: entry.read_transfer_count as u64,
            io_write: entry.write_transfer_count as u64,
            name,
        });

        if entry.next_entry_offset == 0 {
            break;
        }
        offset += entry.next_entry_offset as usize;
    }

    result
}

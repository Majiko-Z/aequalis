//! FPS from RivaTuner Statistics Server's shared memory.
//!
//! RTSS is the source MSI Afterburner / many game overlays use. If it is not
//! running (or OSD support is off), every function here returns `None` and the
//! overlay shows `—` instead of inventing a number.

use windows::core::w;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ,
};

const SIGNATURE: u32 = 0x5353_5452; // 'RTSS'
const ENTRY_SIZE_MIN: usize = 284;

unsafe fn read_u32(base: *const u8, offset: usize) -> u32 {
    std::ptr::read_unaligned(base.add(offset) as *const u32)
}

pub fn rtss_fps(pid: u32) -> Option<f32> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let mapping = OpenFileMappingW(FILE_MAP_READ.0, false, w!("RTSSSharedMemoryV2")).ok()?;
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() {
            let _ = CloseHandle(mapping);
            return None;
        }
        let base = view.Value as *const u8;

        let result = (|| {
            if read_u32(base, 0) != SIGNATURE {
                return None;
            }
            let entry_size = read_u32(base, 8) as usize;
            let array_offset = read_u32(base, 12) as usize;
            let array_size = read_u32(base, 16) as usize;
            if entry_size < ENTRY_SIZE_MIN
                || entry_size > 4096
                || array_offset < 32
                || array_offset > 1024 * 1024
                || array_size > 256
            {
                return None;
            }

            for index in 0..array_size {
                let entry = base.add(array_offset + index * entry_size);
                if read_u32(entry, 0) != pid {
                    continue;
                }
                let time0 = read_u32(entry, 268);
                let time1 = read_u32(entry, 272);
                let frames = read_u32(entry, 276);
                let frame_time = read_u32(entry, 280);
                if time1 > time0 && frames > 0 {
                    return Some(frames as f32 * 1000.0 / (time1 - time0) as f32);
                }
                if frame_time > 0 {
                    return Some(1_000_000.0 / frame_time as f32);
                }
            }
            None
        })();

        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(mapping);
        result
    }
}

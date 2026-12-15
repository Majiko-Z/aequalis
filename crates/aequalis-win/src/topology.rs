use std::collections::HashMap;

use aequalis_ipc::{CpuInfo, Topology};
use windows::Win32::System::SystemInformation::{
    CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
};
use windows::Win32::System::Threading::{GetActiveProcessorCount, GetActiveProcessorGroupCount};

/// Enumerate logical processors, their processor group, SMT siblings and
/// hybrid efficiency class. Falls back to a flat list when CPU Sets are not
/// available (Windows 10 1709+ provides them).
pub fn topology() -> Topology {
    let groups = unsafe { GetActiveProcessorGroupCount() };
    let mut logical = 0u32;
    for group in 0..groups {
        logical += unsafe { GetActiveProcessorCount(group) };
    }

    let mut cpus: Vec<CpuInfo> = Vec::new();
    unsafe {
        let mut needed = 0u32;
        let _ = GetSystemCpuSetInformation(None, 0, &mut needed, None, Some(0));
        if needed > 0 {
            let mut buffer = vec![0u8; needed as usize];
            let mut returned = 0u32;
            let ok = GetSystemCpuSetInformation(
                Some(buffer.as_mut_ptr() as *mut SYSTEM_CPU_SET_INFORMATION),
                needed,
                &mut returned,
                None,
                Some(0),
            );
            if ok.as_bool() {
                let mut offset = 0usize;
                while offset + std::mem::size_of::<u32>() * 2 <= returned as usize {
                    let info = &*(buffer.as_ptr().add(offset) as *const SYSTEM_CPU_SET_INFORMATION);
                    let size = info.Size as usize;
                    if size == 0 {
                        break;
                    }
                    if info.Type == CpuSetInformation {
                        let set = info.Anonymous.CpuSet;
                        cpus.push(CpuInfo {
                            id: set.Id,
                            group: set.Group,
                            index: set.LogicalProcessorIndex,
                            core: set.CoreIndex,
                            efficiency: set.EfficiencyClass,
                            kind: String::new(),
                            smt: false,
                        });
                    }
                    offset += size;
                }
            }
        }
    }

    if cpus.is_empty() {
        for index in 0..logical {
            cpus.push(CpuInfo {
                id: index,
                group: 0,
                index: index as u8,
                core: index as u8,
                efficiency: 0,
                kind: "std".to_string(),
                smt: false,
            });
        }
    }

    let mut core_counts: HashMap<(u16, u8), u32> = HashMap::new();
    for cpu in &cpus {
        *core_counts.entry((cpu.group, cpu.core)).or_insert(0) += 1;
    }
    for cpu in &mut cpus {
        cpu.smt = core_counts
            .get(&(cpu.group, cpu.core))
            .copied()
            .unwrap_or(1)
            > 1;
    }

    let hybrid = cpus.iter().any(|cpu| cpu.efficiency > 0);
    for cpu in &mut cpus {
        cpu.kind = if !hybrid {
            "std".to_string()
        } else if cpu.efficiency == 0 {
            "p".to_string()
        } else {
            "e".to_string()
        };
    }
    cpus.sort_by_key(|cpu| (cpu.group, cpu.index));

    let p_cores = cpus.iter().filter(|cpu| cpu.kind == "p").count() as u32;
    let e_cores = cpus.iter().filter(|cpu| cpu.kind == "e").count() as u32;

    Topology {
        logical_cpus: logical.max(cpus.len() as u32),
        groups,
        hybrid,
        p_cores,
        e_cores,
        cpus,
    }
}

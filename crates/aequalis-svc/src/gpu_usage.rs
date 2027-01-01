//! System GPU utilization from the Windows GPU Engine perf counters.
//!
//! The overlay uses this as a lightweight companion to the CPU/MEM readouts.
//! It is intentionally sampling (1 Hz) and does not require elevation.

use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use windows::core::w;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA,
};

static LATEST: Mutex<Option<f32>> = Mutex::new(None);

/// Starts the background sampler and returns once PDH initialization has been
/// attempted. The latest value is `None` until the first valid sample arrives.
pub fn start() -> Result<(), String> {
    let (ready_tx, ready_rx) = mpsc::channel();
    thread::spawn(move || {
        let result = run(ready_tx);
        if let Err(err) = result {
            eprintln!("GPU usage sampler stopped: {err}");
        }
    });
    ready_rx
        .recv()
        .unwrap_or_else(|_| Err("GPU usage sampler thread exited".to_string()))
}

fn run(ready_tx: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    let mut query = PDH_HQUERY::default();
    let status = unsafe { PdhOpenQueryW(None, 0, &mut query) };
    if status != 0 {
        let message = format!("PdhOpenQueryW failed: {status}");
        let _ = ready_tx.send(Err(message.clone()));
        return Err(message);
    }

    let mut counter = PDH_HCOUNTER::default();
    let status = unsafe {
        PdhAddEnglishCounterW(
            query,
            w!("\\GPU Engine(*)\\Utilization Percentage"),
            0,
            &mut counter,
        )
    };
    if status != 0 {
        let message = format!("PdhAddEnglishCounterW failed: {status}");
        let _ = ready_tx.send(Err(message.clone()));
        return Err(message);
    }

    // The first collection establishes the baseline for rate counters.
    unsafe {
        let _ = PdhCollectQueryData(query);
    }
    let _ = ready_tx.send(Ok(()));

    loop {
        thread::sleep(Duration::from_secs(1));
        unsafe {
            if PdhCollectQueryData(query) == 0 {
                if let Some(value) = read_utilization(counter) {
                    if let Ok(mut latest) = LATEST.lock() {
                        *latest = Some(value);
                    }
                }
            }
        }
    }
}

fn read_utilization(counter: PDH_HCOUNTER) -> Option<f32> {
    let mut size = 0u32;
    let mut count = 0u32;
    let mut status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
    };
    if status != PDH_MORE_DATA || size == 0 {
        return None;
    }

    let mut buffer = vec![0u64; (size as usize + 7) / 8];
    status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            Some(buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
        )
    };
    if status != 0 {
        return None;
    }

    let mut total = 0.0f64;
    let items = buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W;
    for index in 0..count as usize {
        let item = unsafe { &*items.add(index) };
        if item.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA {
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            if value.is_finite() && value > 0.0 {
                total += value;
            }
        }
    }
    Some((total.min(100.0)) as f32)
}

pub fn latest() -> Option<f32> {
    LATEST.lock().ok().and_then(|value| *value)
}

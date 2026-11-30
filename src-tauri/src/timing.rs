//! Phase timing for downloads, enabled with `ZORRAMANGA_TIMING=1` (prints a table to stderr).
//! Costs one atomic load per call when disabled.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static ENABLED: AtomicU8 = AtomicU8::new(2); // 2 = not read yet
static PHASES: Mutex<BTreeMap<&'static str, (Duration, u64, u64)>> = Mutex::new(BTreeMap::new());

pub fn enabled() -> bool {
    match ENABLED.load(Ordering::Relaxed) {
        2 => {
            let on = std::env::var_os("ZORRAMANGA_TIMING").is_some_and(|v| v != "0");
            ENABLED.store(on as u8, Ordering::Relaxed);
            on
        }
        v => v == 1,
    }
}

/// Adds `d` (and `bytes` handled) to the phase `name`.
pub fn add(name: &'static str, d: Duration, bytes: u64) {
    if enabled() {
        let mut p = PHASES.lock().expect("timing lock");
        let e = p.entry(name).or_default();
        e.0 += d;
        e.1 += 1;
        e.2 += bytes;
    }
}

/// Runs `f`, charging its wall time to `name`.
pub fn time<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    if !enabled() {
        return f();
    }
    let t = Instant::now();
    let r = f();
    add(name, t.elapsed(), 0);
    r
}

/// Prints and clears the table. `wall` is the end-to-end time it should be compared with.
/// Summed phase times of parallel work exceed wall time: the table lists CPU/wait time per phase.
pub fn report(label: &str, wall: Duration) {
    if !enabled() {
        return;
    }
    let phases = std::mem::take(&mut *PHASES.lock().expect("timing lock"));
    eprintln!("TIMING {label}: wall {:.2}s", wall.as_secs_f64());
    eprintln!("TIMING {:<18} {:>9} {:>7} {:>10} {:>10}", "phase", "total s", "calls", "avg ms", "MB/s");
    for (name, (d, n, bytes)) in phases {
        let secs = d.as_secs_f64();
        let mbs = if bytes > 0 && secs > 0.0 { format!("{:.1}", bytes as f64 / 1e6 / secs) } else { "-".into() };
        eprintln!("TIMING {name:<18} {secs:>9.2} {n:>7} {:>10.1} {mbs:>10}", secs * 1000.0 / n.max(1) as f64);
    }
}

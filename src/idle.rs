//! Is this a good moment for heavy work? Reading handwriting takes most of a laptop's processor
//! and over 1 GB of memory, so it waits until nobody is using the computer and it is plugged in.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// This long without a key press or mouse move counts as being away.
const AWAY: Duration = Duration::from_secs(180);

/// Nobody is using the computer, and it isn't running on its battery.
pub fn free() -> bool {
    // Where eru can't tell, only the battery counts.
    system::unused_for().is_none_or(|t| t >= AWAY) && !system::on_battery()
}

/// May the page that is being read right now be dropped when the user comes back?
static CAN_STOP: AtomicBool = AtomicBool::new(false);

pub fn can_stop(yes: bool) {
    CAN_STOP.store(yes, Ordering::Relaxed);
}

/// The user came back, so the page was left for later.
#[derive(Debug)]
pub struct Paused;

impl std::fmt::Display for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("paused, because the computer is in use")
    }
}

impl std::error::Error for Paused {}

/// The readers call this between words. It looks at most every 2 seconds.
pub fn check() -> Result<(), Paused> {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    if !CAN_STOP.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut looked = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
    if looked.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
        return Ok(());
    }
    *looked = Some(Instant::now());
    if free() { Ok(()) } else { Err(Paused) }
}

#[cfg(windows)]
mod system {
    use std::time::Duration;

    #[repr(C)]
    struct LastInput {
        size: u32,
        time: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Power {
        plugged_in: u8,
        battery: u8,
        percent: u8,
        saver: u8,
        left: u32,
        full: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(info: *mut LastInput) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
        fn GetSystemPowerStatus(status: *mut Power) -> i32;
    }

    pub fn unused_for() -> Option<Duration> {
        let mut info = LastInput {
            size: size_of::<LastInput>() as u32,
            time: 0,
        };
        // SAFETY: `info` has the layout and size Windows expects.
        let (ok, now) = unsafe { (GetLastInputInfo(&mut info), GetTickCount()) };
        // The clock starts over every 49 days.
        (ok != 0).then(|| Duration::from_millis(now.wrapping_sub(info.time).into()))
    }

    pub fn on_battery() -> bool {
        let mut p = Power::default();
        // SAFETY: `p` has the layout Windows expects.
        unsafe { GetSystemPowerStatus(&mut p) != 0 && p.plugged_in == 0 }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::time::Duration;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
    }

    pub fn unused_for() -> Option<Duration> {
        const SESSION: i32 = 0;
        const ANY_INPUT: u32 = u32::MAX;
        // SAFETY: this only reads a number.
        let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(SESSION, ANY_INPUT) };
        Duration::try_from_secs_f64(seconds).ok()
    }

    pub fn on_battery() -> bool {
        std::process::Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("'Battery Power'"))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::time::Duration;

    /// Every Linux desktop has its own way to ask, so eru doesn't.
    pub fn unused_for() -> Option<Duration> {
        None
    }

    pub fn on_battery() -> bool {
        let Ok(supplies) = std::fs::read_dir("/sys/class/power_supply") else {
            return false;
        };
        supplies.flatten().any(|s| {
            let read = |name| std::fs::read_to_string(s.path().join(name)).unwrap_or_default();
            // A wireless mouse has a battery too, with the scope "Device".
            read("type").trim() == "Battery"
                && read("scope").trim() != "Device"
                && read("status").trim() == "Discharging"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_the_system_works() {
        // What it says depends on the computer; it must not crash or say nonsense.
        if let Some(t) = system::unused_for() {
            assert!(t < Duration::from_secs(60 * 86400), "{t:?}");
        }
        free();
        can_stop(false);
        assert!(check().is_ok(), "only stops when it may");
    }
}

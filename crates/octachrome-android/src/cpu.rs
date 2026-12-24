//! Where a thread runs and how urgent it is. A phone's processor has slow and fast cores, and Android puts a thread
//! that sleeps between two frames on a slow one: on the AYN Thor the engine and the screens do not fit there
//! (docs/roadmap.md, *Hardware status*).

use std::{fs::read_to_string, sync::OnceLock};

/// Nice values, as `android.os.Process` names them.
pub const URGENT_AUDIO: i32 = -19;
pub const AUDIO: i32 = -16;
pub const DISPLAY: i32 = -8;

/// Keep this thread, and those it starts, off the slowest cores, with this priority. Says what it got.
pub fn hurry(nice: i32) -> String {
    let pinned = stay_fast();
    // SAFETY: a plain call about the calling thread (0).
    let urgent = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) } == 0;
    format!(
        "cores {}, priority {}",
        if pinned {
            format!("{:?}", fast_cores())
        } else {
            "any".into()
        },
        if urgent {
            nice.to_string()
        } else {
            "normal".into()
        }
    )
}

/// Ask for the fast cores again. Android moves the app between groups of cores, and going through the group of the
/// slow ones loses the choice; so whoever cares repeats it every second or so.
pub fn stay_fast() -> bool {
    let fast = fast_cores();
    // SAFETY: a plain call about the calling thread (0); `set` is a plain bitmap filled before it is read.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        fast.iter().for_each(|&c| libc::CPU_SET(c, &mut set));
        !fast.is_empty() && libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set) == 0
    }
}

/// Every core but the slowest kind. Empty when they are all the same or the system does not say.
fn fast_cores() -> &'static [usize] {
    static FAST: OnceLock<Vec<usize>> = OnceLock::new();
    FAST.get_or_init(find_fast_cores)
}

fn find_fast_cores() -> Vec<usize> {
    let capacity = |c: usize| -> Option<u32> {
        read_to_string(format!("/sys/devices/system/cpu/cpu{c}/cpu_capacity"))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    let cores: Vec<(usize, u32)> = (0..64).map_while(|c| Some((c, capacity(c)?))).collect();
    let Some(slowest) = cores.iter().map(|c| c.1).min() else {
        return Vec::new();
    };
    cores
        .into_iter()
        .filter(|c| c.1 > slowest)
        .map(|c| c.0)
        .collect()
}

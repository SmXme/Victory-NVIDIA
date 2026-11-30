//! Thread affinity the title asks for (`VICTORY_AFFINITY`).
//!
//! Ported from op-lite/victory-scarlett (`scarlett/scarlett-fox`).
//! The title creates its threads suspended and pins each to the console's
//! cores (`SetThreadGroupAffinity`, e.g. its five command-list recorders to
//! mask 0x1f00 = logical processors 8-12), Bink pins its workers with
//! `SetThreadAffinityMask` and sets ideal processors. On hybrid Intel CPUs
//! (e.g. i5-13600K) those masks squeeze busy threads onto a few cores.
//!
//! `VICTORY_AFFINITY=free` (default OFF, i.e. console): calls from title code
//! succeed, report the previous mask the title set (or the thread's real one)
//! and are remembered per thread id, so a get after a set returns what the
//! title expects, but the thread is not narrowed. `VICTORY_AFFINITY=console`:
//! passed to Windows as before. Only the title's imports reach these functions;
//! the layer's own threads are never touched.
//!
//! `VICTORY_AFFINITY=fast` (ported from trustno1-coder/VIctory-NVIDIA
//! `VICTORY_TITLE_AFFINITY=fast`, GPL-3.0-or-later): the title's masks are
//! applied, its processor `i` taken as the host's `i`-th fastest: fast cores
//! first (efficiency class), one logical processor per physical core before
//! their hyperthread siblings, then by number. The title pins its busiest
//! workers to 0-7, as on the console's eight alike cores; on an i7-14700K
//! (P-cores 0-15, two threads each, E-cores 16-27) 0-7 are four P-cores,
//! with `fast` they are the eight.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{HleModule, hle_export};

/// `GROUP_AFFINITY`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupAffinity {
    pub mask: usize,
    pub group: u16,
    pub reserved: [u16; 3],
}

/// `PROCESSOR_NUMBER`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessorNumber {
    pub group: u16,
    pub number: u8,
    pub reserved: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Free,
    Console,
    Fast,
}

fn mode() -> Mode {
    static MODE: AtomicU8 = AtomicU8::new(0);
    match MODE.load(Relaxed) {
        1 => return Mode::Free,
        2 => return Mode::Console,
        3 => return Mode::Fast,
        _ => {}
    }
    let m = match std::env::var("VICTORY_AFFINITY").ok().as_deref().map(str::trim) {
        Some("free") => Mode::Free,
        Some("fast") => match fast_first() {
            Some(order) => {
                tracing::info!(order = ?order, "thread affinity: the title's processors mapped onto the host's fastest first (VICTORY_AFFINITY=fast)");
                Mode::Fast
            }
            None => {
                tracing::warn!("VICTORY_AFFINITY=fast: the host's processors could not be read, using console");
                Mode::Console
            }
        },
        None | Some("") | Some("console") => Mode::Console,
        Some(other) => {
            tracing::warn!(value = other, "VICTORY_AFFINITY: unknown value, using console");
            Mode::Console
        }
    };
    MODE.store(
        match m {
            Mode::Free => 1,
            Mode::Console => 2,
            Mode::Fast => 3,
        },
        Relaxed,
    );
    m
}

/// The host's logical processors of group 0, fastest first (see the module
/// note). `None` if they could not be read.
fn fast_first() -> Option<&'static [u8]> {
    static ORDER: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    ORDER
        .get_or_init(|| {
            use windows_sys::Win32::System::SystemInformation::{GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION};
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            let mut bytes = 0u32;
            // SAFETY: a size query, then the call into a buffer of that size.
            unsafe { GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut bytes, GetCurrentProcess(), 0) };
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
            // SAFETY: as above; the buffer holds `bytes` bytes, aligned for the records.
            let ok = unsafe {
                GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), bytes, &mut bytes, GetCurrentProcess(), 0)
            };
            if ok == 0 {
                return None;
            }
            let mut cpus = Vec::new();
            let mut at = 0usize;
            while at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
                // SAFETY: a record inside the buffer; each says its own size.
                let info = unsafe { &*(buffer.as_ptr().cast::<u8>().add(at).cast::<SYSTEM_CPU_SET_INFORMATION>()) };
                if info.Size == 0 {
                    break;
                }
                // SAFETY: the record's type is CpuSet (the only one there is).
                let set = unsafe { &info.Anonymous.CpuSet };
                if set.Group == 0 {
                    cpus.push(Cpu { number: set.LogicalProcessorIndex, class: set.EfficiencyClass, core: set.CoreIndex });
                }
                at += info.Size as usize;
            }
            (!cpus.is_empty()).then(|| order_fast_first(&cpus))
        })
        .as_deref()
}

#[derive(Debug, Clone, Copy)]
struct Cpu {
    number: u8,
    class: u8,
    /// The physical core it belongs to (hyperthread siblings share it).
    core: u8,
}

/// Fastest class first; within it one logical processor per physical core,
/// then the siblings; then by number.
fn order_fast_first(cpus: &[Cpu]) -> Vec<u8> {
    let mut keyed: Vec<(u8, usize, u8)> = cpus
        .iter()
        .map(|c| {
            let sibling = cpus.iter().filter(|o| o.core == c.core && o.number < c.number).count();
            (c.class, sibling, c.number)
        })
        .collect();
    keyed.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    keyed.into_iter().map(|k| k.2).collect()
}

/// The title's mask with its processor `i` taken as the `i`-th of `order`;
/// bits past `order` stay as they are.
fn remap_mask(mask: usize, order: &[u8]) -> usize {
    let mut out = 0usize;
    for i in 0..usize::BITS as usize {
        if mask & (1 << i) == 0 {
            continue;
        }
        let to = order.get(i).map_or(i, |&p| p as usize);
        if to < usize::BITS as usize {
            out |= 1 << to;
        }
    }
    out
}

/// What the title asked for, for the host: in `fast` mode its processors
/// remapped, as they are otherwise.
fn for_host(mask: usize) -> usize {
    match (mode(), fast_first()) {
        (Mode::Fast, Some(order)) => match remap_mask(mask, order) {
            0 => mask,
            m => m,
        },
        _ => mask,
    }
}

/// What the title asked for, per thread id, and what it has asked so far.
#[derive(Debug, Default)]
pub struct Book {
    masks: HashMap<u32, GroupAffinity>,
    ideal: HashMap<u32, ProcessorNumber>,
    /// Mask -> how many set calls asked for it.
    seen: BTreeMap<usize, u64>,
    ignored: u64,
    ideal_ignored: u64,
    /// Set calls counted in the last summary.
    logged: u64,
}

impl Book {
    /// Records a set the title made; returns what the title set before, if anything.
    pub fn set(&mut self, thread: u32, affinity: GroupAffinity) -> Option<GroupAffinity> {
        self.ignored += 1;
        *self.seen.entry(affinity.mask).or_default() += 1;
        self.masks.insert(thread, GroupAffinity { reserved: [0; 3], ..affinity })
    }

    /// What the title last set for `thread`.
    pub fn get(&self, thread: u32) -> Option<GroupAffinity> {
        self.masks.get(&thread).copied()
    }

    /// Records an ideal processor; returns the one the title set before.
    pub fn set_ideal(&mut self, thread: u32, ideal: ProcessorNumber) -> Option<ProcessorNumber> {
        self.ideal_ignored += 1;
        self.ideal.insert(thread, ProcessorNumber { reserved: 0, ..ideal })
    }

    /// "N set calls ignored, masks seen: 0x1f00 x5, 0xff x8" (most asked first).
    pub fn summary(&self) -> String {
        let mut seen: Vec<_> = self.seen.iter().collect();
        seen.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let masks: Vec<String> = seen.iter().map(|(m, n)| format!("{m:#x} x{n}")).collect();
        let mut line = format!(
            "thread affinity: {} set calls ignored, masks seen: {}",
            self.ignored,
            if masks.is_empty() { "none".into() } else { masks.join(", ") }
        );
        if self.ideal_ignored > 0 {
            line += &format!("; {} ideal-processor calls ignored", self.ideal_ignored);
        }
        line
    }
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    let mut book = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    f(book.get_or_insert_with(Book::default))
}

fn note_ignored() {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        tracing::info!("thread affinity: title masks are not applied (VICTORY_AFFINITY=free)");
        // SAFETY: registering a plain function with the CRT.
        unsafe { atexit(at_exit) };
    });
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if last.is_none_or(|t| now - t >= Duration::from_secs(5)) {
        *last = Some(now);
        drop(last);
        log_summary();
    }
}

fn log_summary() {
    if let Some(line) = with_book(|b| {
        (b.ignored + b.ideal_ignored != b.logged).then(|| {
            b.logged = b.ignored + b.ideal_ignored;
            b.summary()
        })
    }) {
        tracing::info!("{line}");
    }
}

extern "C" fn at_exit() {
    log_summary();
}

unsafe extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "SetThreadGroupAffinity"]
    fn host_set_group(thread: *mut c_void, affinity: *const GroupAffinity, previous: *mut GroupAffinity) -> i32;
    #[link_name = "GetThreadGroupAffinity"]
    fn host_get_group(thread: *mut c_void, affinity: *mut GroupAffinity) -> i32;
    #[link_name = "SetThreadAffinityMask"]
    fn host_set_mask(thread: *mut c_void, mask: usize) -> usize;
    #[link_name = "SetThreadIdealProcessorEx"]
    fn host_set_ideal(thread: *mut c_void, ideal: *const ProcessorNumber, previous: *mut ProcessorNumber) -> i32;
    #[link_name = "GetThreadIdealProcessorEx"]
    fn host_get_ideal(thread: *mut c_void, ideal: *mut ProcessorNumber) -> i32;
    #[link_name = "GetThreadId"]
    fn host_thread_id(thread: *mut c_void) -> u32;
}

fn thread_id(thread: *mut c_void) -> Option<u32> {
    // SAFETY: a query on the title's handle.
    let id = unsafe { host_thread_id(thread) };
    (id != 0).then_some(id)
}

fn real_group(thread: *mut c_void) -> Option<GroupAffinity> {
    let mut a = GroupAffinity::default();
    // SAFETY: a query into our own struct.
    (unsafe { host_get_group(thread, &mut a) } != 0).then_some(a)
}

pub extern "system" fn SetThreadGroupAffinity(
    thread: *mut c_void,
    affinity: *const GroupAffinity,
    previous: *mut GroupAffinity,
) -> i32 {
    if mode() == Mode::Fast && !affinity.is_null() {
        // SAFETY: the title passes a valid GROUP_AFFINITY.
        let mut asked = unsafe { *affinity };
        if asked.group == 0 {
            asked.mask = for_host(asked.mask);
        }
        // SAFETY: the title's handle and out pointer, our copy of its affinity.
        return unsafe { host_set_group(thread, &asked, previous) };
    }
    let id = thread_id(thread);
    let (Mode::Free, Some(id), false) = (mode(), id, affinity.is_null()) else {
        // SAFETY: the title's own arguments.
        return unsafe { host_set_group(thread, affinity, previous) };
    };
    // SAFETY: the title passes a valid GROUP_AFFINITY.
    let asked = unsafe { *affinity };
    let before = with_book(|b| b.set(id, asked)).or_else(|| real_group(thread)).unwrap_or_default();
    if !previous.is_null() {
        // SAFETY: the title passes room for one GROUP_AFFINITY.
        unsafe { *previous = before };
    }
    note_ignored();
    1
}

pub extern "system" fn GetThreadGroupAffinity(thread: *mut c_void, affinity: *mut GroupAffinity) -> i32 {
    if mode() == Mode::Free
        && !affinity.is_null()
        && let Some(set) = thread_id(thread).and_then(|id| with_book(|b| b.get(id)))
    {
        // SAFETY: the title passes room for one GROUP_AFFINITY.
        unsafe { *affinity = set };
        return 1;
    }
    // SAFETY: the title's own arguments.
    unsafe { host_get_group(thread, affinity) }
}

pub extern "system" fn SetThreadAffinityMask(thread: *mut c_void, mask: usize) -> usize {
    if mode() == Mode::Fast {
        // SAFETY: the title's handle, its mask remapped.
        return unsafe { host_set_mask(thread, for_host(mask)) };
    }
    let (Mode::Free, Some(id), true) = (mode(), thread_id(thread), mask != 0) else {
        // SAFETY: the title's own arguments.
        return unsafe { host_set_mask(thread, mask) };
    };
    let before = with_book(|b| b.set(id, GroupAffinity { mask, ..Default::default() }))
        .or_else(|| real_group(thread))
        .map_or(0, |a| a.mask);
    note_ignored();
    // A previous mask of 0 would read as failure.
    if before == 0 { mask } else { before }
}

pub extern "system" fn SetThreadIdealProcessorEx(
    thread: *mut c_void,
    ideal: *const ProcessorNumber,
    previous: *mut ProcessorNumber,
) -> i32 {
    if mode() == Mode::Fast
        && !ideal.is_null()
        && let Some(order) = fast_first()
    {
        // SAFETY: the title passes a valid PROCESSOR_NUMBER.
        let mut asked = unsafe { *ideal };
        if asked.group == 0
            && let Some(&to) = order.get(usize::from(asked.number))
        {
            asked.number = to;
        }
        // SAFETY: the title's handle and out pointer, our copy of its choice.
        return unsafe { host_set_ideal(thread, &asked, previous) };
    }
    let (Mode::Free, Some(id), false) = (mode(), thread_id(thread), ideal.is_null()) else {
        // SAFETY: the title's own arguments.
        return unsafe { host_set_ideal(thread, ideal, previous) };
    };
    // SAFETY: the title passes a valid PROCESSOR_NUMBER.
    let asked = unsafe { *ideal };
    let before = with_book(|b| b.set_ideal(id, asked)).or_else(|| {
        let mut p = ProcessorNumber::default();
        // SAFETY: a query into our own struct.
        (unsafe { host_get_ideal(thread, &mut p) } != 0).then_some(p)
    });
    if !previous.is_null() {
        // SAFETY: the title passes room for one PROCESSOR_NUMBER.
        unsafe { *previous = before.unwrap_or_default() };
    }
    note_ignored();
    1
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "affinity",
        dlls: &[
            "kernel32.dll",
            "kernelbase.dll",
            "api-ms-win-core-processtopology-*",
            "api-ms-win-core-processthreads-*",
        ],
        exports: vec![
            hle_export!(SetThreadGroupAffinity),
            hle_export!(GetThreadGroupAffinity),
            hle_export!(SetThreadAffinityMask),
            hle_export!(SetThreadIdealProcessorEx),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(m: usize) -> GroupAffinity {
        GroupAffinity { mask: m, group: 0, reserved: [7; 3] }
    }

    #[test]
    fn a_get_after_a_set_returns_what_was_set() {
        let mut b = Book::default();
        assert_eq!(b.get(10), None);
        assert_eq!(b.set(10, mask(0x1f00)), None);
        assert_eq!(b.get(10), Some(GroupAffinity { mask: 0x1f00, group: 0, reserved: [0; 3] }));
        assert_eq!(b.set(10, mask(0xff)).map(|a| a.mask), Some(0x1f00));
        assert_eq!(b.get(10).map(|a| a.mask), Some(0xff));
        assert_eq!(b.get(11), None);
    }

    #[test]
    fn summary_counts_masks_most_asked_first() {
        let mut b = Book::default();
        for t in 0..5 {
            b.set(t, mask(0x1f00));
        }
        b.set(20, mask(0xff));
        b.set(21, mask(0x3fff));
        b.set(22, mask(0x3fff));
        assert_eq!(b.summary(), "thread affinity: 8 set calls ignored, masks seen: 0x1f00 x5, 0x3fff x2, 0xff x1");
        b.set_ideal(20, ProcessorNumber { group: 0, number: 3, reserved: 9 });
        assert_eq!(
            b.set_ideal(20, ProcessorNumber::default()),
            Some(ProcessorNumber { group: 0, number: 3, reserved: 0 })
        );
        assert!(b.summary().ends_with("; 2 ideal-processor calls ignored"), "{}", b.summary());
    }

    /// i7-14700K: P-cores 0-15 two threads each (core = number / 2), E-cores
    /// 16-27. The title's 0-7 become one thread on each of the eight P-cores.
    #[test]
    fn the_titles_low_processors_are_one_per_fast_core() {
        let cpus: Vec<Cpu> = (0..28u8)
            .map(|n| if n < 16 { Cpu { number: n, class: 1, core: n / 2 } } else { Cpu { number: n, class: 0, core: n - 8 } })
            .collect();
        let order = order_fast_first(&cpus);
        assert_eq!(&order[..16], &[0, 2, 4, 6, 8, 10, 12, 14, 1, 3, 5, 7, 9, 11, 13, 15]);
        assert_eq!(&order[16..], &(16..28u8).collect::<Vec<_>>()[..]);
        assert_eq!(remap_mask(0xff, &order), 0x5555);
        assert_eq!(remap_mask(0x1f00, &order), (1 << 1) | (1 << 3) | (1 << 5) | (1 << 7) | (1 << 9));
        assert_eq!(remap_mask(0xfff_ffff, &order), 0xfff_ffff);
        assert_eq!(remap_mask(1 << 40, &order), 1 << 40);
        // All alike, no siblings: nothing moves.
        let alike: Vec<Cpu> = (0..16u8).map(|n| Cpu { number: n, class: 0, core: n }).collect();
        let order = order_fast_first(&alike);
        for mask in [0x1, 0xff, 0x1f00, 0x2000, 0xffff] {
            assert_eq!(remap_mask(mask, &order), mask);
        }
    }

    #[test]
    fn empty_summary() {
        assert_eq!(Book::default().summary(), "thread affinity: 0 set calls ignored, masks seen: none");
    }
}

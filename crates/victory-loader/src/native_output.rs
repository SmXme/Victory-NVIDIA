//! `VICTORY_NATIVE_OUTPUT`: the title presents at the screen's shape instead
//! of the Series X's 3840x2160 (3440x1440 on a 21:9 screen: nothing
//! stretched, nothing boxed).
//!
//! Ported from trustno1-coder/VIctory-NVIDIA (`apps/victory/src/
//! native_1440p.rs`, `prepare`, itself from DexNom/VIctory,
//! GPL-3.0-or-later): there the bytes are patched before the image is
//! mapped, here on the mapped image (as [`crate::hooks`]). Every place is
//! checked against the stock bytes first (their BLAKE3 where the stock
//! bytes are not written down); nothing is written if one differs.
//!
//! What is patched, on the 1.0.2.1 Series X image:
//! - the settings collection's copy (`+0x1D70B98`), which every store of
//!   the title's settings goes through: its last store of the video block
//!   jumps to code of ours in padding (`+0x55FF285`), which writes the three
//!   video settings Series S's preset sets (legacy UI flag 1, legacy UI size
//!   3840x2160) with our output size, then jumps back. Menus and HUD are
//!   then laid out on the 4K canvas they are authored for and scaled onto
//!   the output.
//! - the UI memory pool (`+0x247AD4A`, `mov ecx, 0x4000000`): 0x5E00000,
//!   room for the two legacy 3840x2160 surfaces and two 2560x1440 UI
//!   targets (the UI targets stay 2560x1440 at every output size: sized for
//!   3440x1440, too much was left over and the title stopped at an assert).
//!
//! The scene's scale of the output is left to [`crate::hooks`]'s
//! `VICTORY_RENDER_SCALE` (the same immediate, `+0x28F1E7E`): stock 2/3, a
//! 2293x960 scene for a 3440x1440 output. A scene larger than the stock
//! 2560x1440 one does not fit the title's memory budgets (it stops at
//! `+0x2219650`, as the 4K native run O93 did).

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// `1` (or `monitor`): the main monitor's shape at its height, up to 1440
/// lines; `WxH`: that size (1280..=7680 by 720..=4320, multiples of 8).
pub(crate) const NATIVE_OUTPUT_ENV: &str = "VICTORY_NATIVE_OUTPUT";

/// The output for a 16:9 screen, and the size the UI targets keep.
const DEFAULT: (u32, u32) = (2560, 1440);

const SETTINGS_COPY: usize = 0x01d7_0b98;
const SETTINGS_COPY_LEN: usize = 11;
const STOCK_SETTINGS_COPY: &str = "9d8829e6720f7624fd7004b8905ccfd6e1d9c6610ec186100f8350e091344038";
const SETTINGS_CAVE: usize = 0x055f_f285;
const SETTINGS_CAVE_LEN: usize = 59;
const UI_POOL: usize = 0x0247_ad4a;
const STOCK_UI_POOL: [u8; 5] = [0xb9, 0, 0, 0, 4];
/// Two 3840x2160 and two 2560x1440 RGBA8 surfaces, 64 KiB tiled, rounded
/// to 2 MiB (trustno1's test of `prepare`).
const UI_POOL_SIZE: u32 = 0x05e0_0000;
/// The SDR display mode (checked only: it stays 3840x2160).
const SDR_MODE: usize = 0x0615_c100;
const STOCK_SDR_MODE: &str = "abfb5438d8153b6a0b8d08f33f4f0066e5383925b55aacc5f669131f3f51d4cf";
const LEGACY_UI: (u32, u32) = (3840, 2160);

fn usable((w, h): (u32, u32)) -> bool {
    (1280..=7680).contains(&w) && (720..=4320).contains(&h) && w % 8 == 0 && h % 8 == 0
}

/// The output for a monitor of `w` by `h` pixels: 2560x1440 on a 16:9 one,
/// else the monitor's height (at most 1440) and the width of its shape.
fn for_monitor((w, h): (u32, u32)) -> (u32, u32) {
    if w == 0 || h == 0 {
        return DEFAULT;
    }
    if (u64::from(w) * 9).abs_diff(u64::from(h) * 16) * 100 <= u64::from(h) * 16 {
        return DEFAULT;
    }
    let height = h.min(DEFAULT.1) / 8 * 8;
    let width = (u64::from(height) * u64::from(w) / u64::from(h)) as u32 / 8 * 8;
    let size = (width.min(7680), height);
    if usable(size) { size } else { DEFAULT }
}

fn parse(text: &str, monitor: impl FnOnce() -> (u32, u32)) -> Option<(u32, u32)> {
    let text = text.trim();
    if text == "1" || text.eq_ignore_ascii_case("monitor") {
        return Some(for_monitor(monitor()));
    }
    let (w, h) = text.split_once(['x', 'X'])?;
    let size = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    usable(size).then_some(size)
}

fn monitor() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: plain queries.
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    (u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0))
}

/// The code for the padding: the copy's store, the three settings, the
/// jump back after the patched site (see the module's notes).
fn cave_bytes((width, height): (u32, u32)) -> Vec<u8> {
    let pair = |w: u32, h: u32| (u64::from(h) << 32 | u64::from(w)).to_le_bytes();
    let mut cave = Vec::with_capacity(SETTINGS_CAVE_LEN);
    cave.extend_from_slice(&[0xc5, 0xfe, 0x7f, 0x86, 0x38, 0x06, 0, 0]); // vmovdqu [rsi+0x638], ymm0
    cave.extend_from_slice(&[0xc6, 0x86, 0x38, 0x06, 0, 0, 0x01]); // mov byte [rsi+0x638], 1
    cave.extend_from_slice(&[0x48, 0xb8]); // mov rax, legacy size
    cave.extend_from_slice(&pair(LEGACY_UI.0, LEGACY_UI.1));
    cave.extend_from_slice(&[0x48, 0x89, 0x86, 0x3c, 0x06, 0, 0]); // mov [rsi+0x63c], rax
    cave.extend_from_slice(&[0x48, 0xb8]); // mov rax, output size
    cave.extend_from_slice(&pair(width, height));
    cave.extend_from_slice(&[0x48, 0x89, 0x86, 0x54, 0x06, 0, 0]); // mov [rsi+0x654], rax
    cave.extend_from_slice(&[0xc5, 0xf8, 0x77]); // vzeroupper
    let back = (SETTINGS_COPY + SETTINGS_COPY_LEN) as i64 - (SETTINGS_CAVE + cave.len() + 5) as i64;
    cave.push(0xe9); // jmp back
    cave.extend_from_slice(&(back as i32).to_le_bytes());
    debug_assert!(cave.len() <= SETTINGS_CAVE_LEN);
    cave.resize(SETTINGS_CAVE_LEN, 0xcc);
    cave
}

/// `jmp cave` and NOPs over the copy's last store.
fn copy_bytes() -> [u8; SETTINGS_COPY_LEN] {
    let mut site = [0x90; SETTINGS_COPY_LEN];
    site[0] = 0xe9;
    let to = SETTINGS_CAVE as i64 - (SETTINGS_COPY + 5) as i64;
    site[1..5].copy_from_slice(&(to as i32).to_le_bytes());
    site
}

/// The image's bytes at `rva`.
///
/// # Safety
/// `rva..rva + len` lies in the mapped image at `base`.
unsafe fn bytes<'a>(base: usize, rva: usize, len: usize) -> &'a [u8] {
    // SAFETY: forwarded.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) }
}

/// Writes `new` at `rva`.
///
/// # Safety
/// As [`bytes`], and no title code runs yet.
unsafe fn write(base: usize, rva: usize, new: &[u8]) -> bool {
    let at = (base + rva) as *mut u8;
    let mut old = 0;
    // SAFETY: those bytes only, their protection restored below.
    if unsafe { VirtualProtect(at as _, new.len(), PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
        return false;
    }
    // SAFETY: writable now.
    unsafe {
        std::ptr::copy_nonoverlapping(new.as_ptr(), at, new.len());
        VirtualProtect(at as _, new.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as _, new.len());
    }
    true
}

fn stock(bytes: &[u8], hash: &str) -> bool {
    blake3::hash(bytes).to_hex().as_str() == hash
}

/// Applies [`NATIVE_OUTPUT_ENV`] if asked for: the output size, or none
/// (not asked, another build, or a place not as expected).
///
/// # Safety
/// As `crate::hooks::resolution_levers`: the image at `base` was just
/// mapped and no title code has run.
pub(crate) unsafe fn apply(base: usize, hash: &blake3::Hash) -> Option<(u32, u32)> {
    let asked = std::env::var(NATIVE_OUTPUT_ENV).ok()?;
    let Some(size) = parse(&asked, monitor) else {
        tracing::warn!(asked, "{NATIVE_OUTPUT_ENV} wants 1, monitor or WxH (1280..=7680 by 720..=4320, multiples of 8)");
        return None;
    };
    if !hash.to_hex().starts_with(crate::hooks::BUILD_1_0_2_1) {
        // Every image mapped comes here (the title's DLLs too).
        tracing::debug!("{NATIVE_OUTPUT_ENV}: not the 1.0.2.1 executable; nothing patched");
        return None;
    }
    // SAFETY: every place lies in this build's mapped image.
    unsafe {
        let checks = [
            ("SDR display mode", stock(bytes(base, SDR_MODE, 16), STOCK_SDR_MODE)),
            ("settings copy", stock(bytes(base, SETTINGS_COPY, SETTINGS_COPY_LEN), STOCK_SETTINGS_COPY)),
            ("padding for our code", bytes(base, SETTINGS_CAVE, SETTINGS_CAVE_LEN).iter().all(|&b| b == 0xcc)),
            ("UI pool size", bytes(base, UI_POOL, 5) == STOCK_UI_POOL),
        ];
        if let Some((what, _)) = checks.iter().find(|(_, ok)| !ok) {
            tracing::warn!(what, "{NATIVE_OUTPUT_ENV}: a place is not as expected; nothing patched");
            return None;
        }
        let mut pool = STOCK_UI_POOL;
        pool[1..].copy_from_slice(&UI_POOL_SIZE.to_le_bytes());
        let ok = write(base, SETTINGS_CAVE, &cave_bytes(size))
            && write(base, UI_POOL, &pool)
            && write(base, SETTINGS_COPY, &copy_bytes());
        if !ok {
            tracing::warn!("{NATIVE_OUTPUT_ENV}: a write was refused");
            return None;
        }
    }
    tracing::info!(width = size.0, height = size.1, "native output: the title presents at this size ({NATIVE_OUTPUT_ENV})");
    Some(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_follows_the_monitor_shape() {
        assert_eq!(for_monitor((1920, 1080)), (2560, 1440));
        assert_eq!(for_monitor((3840, 2160)), (2560, 1440));
        assert_eq!(for_monitor((3440, 1440)), (3440, 1440));
        assert_eq!(for_monitor((2560, 1080)), (2560, 1080));
        assert_eq!(for_monitor((5120, 1440)), (5120, 1440));
        assert_eq!(for_monitor((2560, 1600)), (2304, 1440));
        assert_eq!(for_monitor((0, 0)), (2560, 1440));
        assert_eq!(parse("1", || (3440, 1440)), Some((3440, 1440)));
        assert_eq!(parse("2560x1440", || (0, 0)), Some((2560, 1440)));
        assert_eq!(parse("2561x1440", || (0, 0)), None);
    }

    #[test]
    fn the_cave_jumps_back_after_the_patched_site() {
        let cave = cave_bytes((3440, 1440));
        assert_eq!(cave.len(), SETTINGS_CAVE_LEN);
        let end = cave.iter().rposition(|&b| b != 0xcc).unwrap() + 1;
        let back = i32::from_le_bytes(cave[end - 4..end].try_into().unwrap());
        assert_eq!((SETTINGS_CAVE + end) as i64 + i64::from(back), (SETTINGS_COPY + SETTINGS_COPY_LEN) as i64);
        // The output size is the second pair written.
        assert_eq!(cave[34..42], (1440u64 << 32 | 3440).to_le_bytes());
        let site = copy_bytes();
        let to = i32::from_le_bytes(site[1..5].try_into().unwrap());
        assert_eq!((SETTINGS_COPY + 5) as i64 + i64::from(to), SETTINGS_CAVE as i64);
    }
}

//! Giving memory back. The server has 256 MB, and glibc's allocator, left alone, keeps it: every time a
//! large block is freed it raises the size below which blocks come from its own heap instead of the
//! system (up to 32 MB), so after a few photos (about 6 MB each once unpacked) they all live in the heap,
//! which is never returned. One look through 23 photos took the server from 41 MB to 153 MB for good; with
//! the connector and a few `fly ssh` sessions beside it, it could not answer for three minutes (23 Dec 2026).
//! Setting the sizes by hand turns that raising off, and the same visit ends at about 50 MB.

/// Blocks this big or bigger come straight from the system and go straight back (glibc's own starting size).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const LARGE: std::ffi::c_int = 128 * 1024;

/// Call once, first thing. Does nothing where the allocator is not glibc's (the owner's Mac).
pub fn give_back_what_is_freed() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
        }
        const M_TRIM_THRESHOLD: std::ffi::c_int = -1;
        const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
        // SAFETY: glibc's documented call; it takes two integers, is safe from any thread and only sets options.
        let set = unsafe { mallopt(M_MMAP_THRESHOLD, LARGE) == 1 && mallopt(M_TRIM_THRESHOLD, LARGE) == 1 };
        if !set {
            tracing::warn!("could not set the allocator's sizes: memory freed after photos may be kept");
        }
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    /// Memory in use now, in MB.
    fn rss_mb() -> usize {
        let pages: usize = std::fs::read_to_string("/proc/self/statm").unwrap().split(' ').nth(1).unwrap().parse().unwrap();
        pages * 4096 / 1024 / 1024
    }

    #[test]
    fn a_run_of_photo_sized_blocks_is_given_back() {
        super::give_back_what_is_freed();
        let before = rss_mb();
        // As photos do: big blocks come and go while small things that stay are made in between.
        let mut small = Vec::new();
        for _ in 0..6 {
            let mut big = Vec::new();
            for _ in 0..12 {
                big.push(vec![1u8; 6 * 1024 * 1024]);
                small.push(vec![1u8; 2048]);
            }
        }
        let kept = rss_mb().saturating_sub(before);
        assert!(kept < 20, "{kept} MB still held after everything big was freed ({} small things stay)", small.len());
    }
}

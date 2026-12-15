/// The page addresses of the writable private mappings (heap, stacks, data) in `maps`, by
/// mapping. Swap cannot reach the read-only code, which the lock preloads again.
#[cfg(any(test, all(target_os = "linux", not(board_host))))]
fn writable_private_ranges(maps: &str) -> Vec<(usize, usize)> {
    maps.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (range, perms) = (fields.next()?, fields.next()?);
            if !perms.starts_with("rw") || !perms.ends_with('p') {
                return None;
            }
            let (start, end) = range.split_once('-')?;
            let start = usize::from_str_radix(start, 16).ok()?;
            let end = usize::from_str_radix(end, 16).ok()?;
            (end > start).then_some((start, end))
        })
        .collect()
}

/// Which pages of the writable private mappings are in RAM now.
#[cfg(all(target_os = "linux", not(board_host), not(test)))]
pub(super) fn resident_pages() -> Vec<usize> {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return Vec::new();
    };
    let page = page_size();
    let mut resident = Vec::new();
    for (start, end) in writable_private_ranges(&maps) {
        let mut flags = vec![0_u8; (end - start).div_ceil(page)];
        // SAFETY: the range is one of our own mappings and `flags` holds one byte per page.
        let status = unsafe {
            libc::mincore(
                start as *mut libc::c_void,
                end - start,
                flags.as_mut_ptr().cast(),
            )
        };
        if status == 0 {
            resident.extend(
                flags
                    .iter()
                    .enumerate()
                    .filter(|(_, flag)| **flag & 1 == 1)
                    .map(|(index, _)| start + index * page),
            );
        }
    }
    resident
}

/// Reads one byte of each page so a page swapped out while the lock was lifted comes back and
/// is locked again; returns how many were read. `process_vm_readv` answers a page that has
/// since been unmapped with an error instead of a signal.
#[cfg(all(target_os = "linux", not(board_host), not(test)))]
pub(super) fn touch_pages(pages: &[usize]) -> usize {
    let mut byte = 0_u8;
    let local = libc::iovec {
        iov_base: (&mut byte as *mut u8).cast(),
        iov_len: 1,
    };
    pages
        .iter()
        .filter(|page| {
            let remote = libc::iovec {
                iov_base: **page as *mut libc::c_void,
                iov_len: 1,
            };
            // SAFETY: both iovecs describe one byte; the kernel reads it from this process.
            unsafe { libc::process_vm_readv(libc::getpid(), &local, 1, &remote, 1, 0) == 1 }
        })
        .count()
}

#[cfg(all(target_os = "linux", not(board_host), not(test)))]
fn page_size() -> usize {
    // SAFETY: sysconf takes no pointers.
    usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096)
}

#[cfg(test)]
mod tests {
    use super::writable_private_ranges;

    #[test]
    fn only_writable_private_mappings_are_listed() {
        let maps = "\
1000-3000 r-xp 00000000 b3:02 11 /opt/octessera/octessera-pi
3000-5000 rw-p 00002000 b3:02 11 /opt/octessera/octessera-pi
5000-9000 rw-p 00000000 00:00 0 [heap]
9000-a000 rw-s 00000000 00:00 0 /dev/shm/x
a000-b000 ---p 00000000 00:00 0
b000-c000 r--p 00000000 00:00 0 [vvar]
";
        assert_eq!(
            writable_private_ranges(maps),
            vec![(0x3000, 0x5000), (0x5000, 0x9000)]
        );
    }
}

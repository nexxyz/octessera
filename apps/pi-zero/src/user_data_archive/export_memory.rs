/// Hands the freed export memory back to the OS. glibc keeps it in the transfer thread's arena
/// otherwise, and the Pi has 448 MB. Call it once the plan and its documents are dropped.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn return_export_memory() {
    // SAFETY: malloc_trim only returns free heap pages to the OS and takes no pointers.
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn return_export_memory() {}

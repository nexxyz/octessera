/// What an export needs of the process memory lock: lifted while it builds its plan, freed
/// memory handed back, then locked again as at startup.
pub(crate) trait ProcessMemory {
    fn unlock(&self);
    fn return_free(&self);
    fn lock(&self);
}

/// Holds the lock lifted; dropping it trims the heap and locks the process again, so the lock
/// comes back on the success and the error path alike.
pub(crate) struct LiftedMemoryLock<M: ProcessMemory> {
    memory: M,
}

impl<M: ProcessMemory> LiftedMemoryLock<M> {
    pub(crate) fn lift(memory: M) -> Self {
        memory.unlock();
        Self { memory }
    }
}

impl<M: ProcessMemory> Drop for LiftedMemoryLock<M> {
    fn drop(&mut self) {
        self.memory.return_free();
        self.memory.lock();
    }
}

pub(crate) struct BoardProcessMemory;

pub(crate) fn lift_memory_lock() -> LiftedMemoryLock<BoardProcessMemory> {
    LiftedMemoryLock::lift(BoardProcessMemory)
}

#[cfg(all(target_os = "linux", not(board_host), not(test)))]
impl ProcessMemory for BoardProcessMemory {
    fn unlock(&self) {
        // SAFETY: munlockall only changes paging for this process and takes no pointers.
        if unsafe { libc::munlockall() } != 0 {
            eprintln!(
                "Memory unlock unavailable: {}",
                std::io::Error::last_os_error()
            );
        }
    }

    fn return_free(&self) {
        #[cfg(target_env = "gnu")]
        // SAFETY: malloc_trim only returns free heap pages to the OS and takes no pointers.
        unsafe {
            libc::malloc_trim(0);
        }
    }

    fn lock(&self) {
        super::lock_process_memory();
    }
}

#[cfg(not(all(target_os = "linux", not(board_host), not(test))))]
impl ProcessMemory for BoardProcessMemory {
    fn unlock(&self) {}
    fn return_free(&self) {}
    fn lock(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Recording(Rc<RefCell<Vec<&'static str>>>);

    impl ProcessMemory for Recording {
        fn unlock(&self) {
            self.0.borrow_mut().push("unlock");
        }
        fn return_free(&self) {
            self.0.borrow_mut().push("trim");
        }
        fn lock(&self) {
            self.0.borrow_mut().push("lock");
        }
    }

    #[test]
    fn the_lock_comes_back_after_a_trim_when_the_work_succeeds() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        {
            let _lifted = LiftedMemoryLock::lift(Recording(calls.clone()));
            assert_eq!(*calls.borrow(), ["unlock"]);
        }
        assert_eq!(*calls.borrow(), ["unlock", "trim", "lock"]);
    }

    #[test]
    fn the_lock_comes_back_after_a_trim_when_the_work_fails() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let work = || -> Result<(), String> {
            let _lifted = LiftedMemoryLock::lift(Recording(calls.clone()));
            Err("export failed".into())
        };
        assert!(work().is_err());
        assert_eq!(*calls.borrow(), ["unlock", "trim", "lock"]);
    }
}

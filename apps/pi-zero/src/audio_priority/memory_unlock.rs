/// What an export needs of the process memory lock: lifted while it builds its plan, freed
/// memory handed back, then locked again as at startup, with the pages that were in RAM before
/// read back in, since swap may have taken some while the lock was lifted.
pub(crate) trait ProcessMemory {
    fn resident_pages(&self) -> Vec<usize>;
    fn unlock(&self);
    fn return_free(&self);
    fn lock(&self) -> Result<(), String>;
    fn touch_pages(&self, pages: &[usize]) -> usize;
}

/// Holds the lock lifted; dropping it trims the heap, locks the process again and re-touches
/// the pages, so the lock comes back on the success and the error path alike.
pub(crate) struct LiftedMemoryLock<M: ProcessMemory> {
    memory: M,
    resident: Vec<usize>,
}

impl<M: ProcessMemory> LiftedMemoryLock<M> {
    pub(crate) fn lift(memory: M) -> Self {
        let resident = memory.resident_pages();
        memory.unlock();
        Self { memory, resident }
    }
}

impl<M: ProcessMemory> Drop for LiftedMemoryLock<M> {
    fn drop(&mut self) {
        self.memory.return_free();
        if let Err(error) = self.memory.lock() {
            eprintln!("Audio memory relock after backup failed: {error}");
        }
        let touched = self.memory.touch_pages(&self.resident);
        eprintln!(
            "Audio memory re-touched {touched} of {} pages after backup",
            self.resident.len()
        );
    }
}

pub(crate) struct BoardProcessMemory;

pub(crate) fn lift_memory_lock() -> LiftedMemoryLock<BoardProcessMemory> {
    LiftedMemoryLock::lift(BoardProcessMemory)
}

#[cfg(all(target_os = "linux", not(board_host), not(test)))]
impl ProcessMemory for BoardProcessMemory {
    fn resident_pages(&self) -> Vec<usize> {
        super::memory_residency::resident_pages()
    }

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

    fn lock(&self) -> Result<(), String> {
        super::memory_lock::try_lock_process_memory()
    }

    fn touch_pages(&self, pages: &[usize]) -> usize {
        super::memory_residency::touch_pages(pages)
    }
}

#[cfg(not(all(target_os = "linux", not(board_host), not(test))))]
impl ProcessMemory for BoardProcessMemory {
    fn resident_pages(&self) -> Vec<usize> {
        Vec::new()
    }
    fn unlock(&self) {}
    fn return_free(&self) {}
    fn lock(&self) -> Result<(), String> {
        Ok(())
    }
    fn touch_pages(&self, _pages: &[usize]) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Recording {
        calls: Rc<RefCell<Vec<String>>>,
        relock: Result<(), String>,
    }

    impl ProcessMemory for Recording {
        fn resident_pages(&self) -> Vec<usize> {
            self.calls.borrow_mut().push("resident".into());
            vec![0x1000, 0x2000]
        }
        fn unlock(&self) {
            self.calls.borrow_mut().push("unlock".into());
        }
        fn return_free(&self) {
            self.calls.borrow_mut().push("trim".into());
        }
        fn lock(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("lock".into());
            self.relock.clone()
        }
        fn touch_pages(&self, pages: &[usize]) -> usize {
            self.calls.borrow_mut().push(format!("touch {pages:x?}"));
            pages.len()
        }
    }

    fn recording(relock: Result<(), String>) -> (Recording, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        (
            Recording {
                calls: calls.clone(),
                relock,
            },
            calls,
        )
    }

    const ORDER: [&str; 5] = ["resident", "unlock", "trim", "lock", "touch [1000, 2000]"];

    #[test]
    fn residency_is_noted_before_the_unlock_and_touched_after_the_relock() {
        let (memory, calls) = recording(Ok(()));
        {
            let _lifted = LiftedMemoryLock::lift(memory);
            assert_eq!(*calls.borrow(), ["resident", "unlock"]);
        }
        assert_eq!(*calls.borrow(), ORDER);
    }

    #[test]
    fn the_pages_come_back_when_the_work_fails() {
        let (memory, calls) = recording(Ok(()));
        let work = || -> Result<(), String> {
            let _lifted = LiftedMemoryLock::lift(memory);
            Err("export failed".into())
        };
        assert!(work().is_err());
        assert_eq!(*calls.borrow(), ORDER);
    }

    #[test]
    fn a_failed_relock_still_touches_the_pages() {
        let (memory, calls) = recording(Err("no memory".into()));
        drop(LiftedMemoryLock::lift(memory));
        assert_eq!(*calls.borrow(), ORDER);
    }
}

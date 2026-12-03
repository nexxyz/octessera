//! Both boards run their startup and runtime loop on a spawned thread, which
//! owns the Jack stream. On-board AutoAux studies measured ~50 us higher
//! lateness and early underruns on Raspberry when the loop ran inline on main;
//! Orange measured the same or slightly better on the thread.

/// Startup used to run on the 8 MiB main thread; keep that budget.
const RUNTIME_STACK_BYTES: usize = 8 * 1024 * 1024;

pub(crate) fn run_on_runtime_thread<T: Send + 'static>(
    run: impl FnOnce() -> T + Send + 'static,
) -> T {
    let runtime = std::thread::Builder::new()
        .name("octessera-runtime".into())
        .stack_size(RUNTIME_STACK_BYTES)
        .spawn(run)
        .expect("runtime thread should start");
    runtime.join().unwrap_or_else(|_| {
        eprintln!("runtime thread panicked");
        std::process::exit(1);
    })
}

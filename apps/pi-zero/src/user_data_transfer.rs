use crate::main_paths::{default_recordings_dir, default_screen_recordings_dir};
use crate::platform_service::{regular_wlan0_ipv4, RegularWlan0Ipv4};
use crate::user_data_archive::{StagedRestore, UserDataDirs};
use playback_runtime::{
    HostMessage, RuntimePlatformRequest, RuntimeStoreResult, RuntimeUserDataRestorePhase,
    RuntimeUserDataRestoreStatus, RuntimeUserDataTransferPhase, RuntimeUserDataTransferStatus,
    USER_DATA_TRANSFER_CODE_ALPHABET, USER_DATA_TRANSFER_CODE_LENGTH,
};
use std::collections::VecDeque;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) type RandomSource = Arc<dyn Fn(&mut [u8]) -> Result<(), String> + Send + Sync>;

pub(crate) fn production_random_source() -> RandomSource {
    Arc::new(fill_cryptographic_random)
}

/// Draws each character from bytes below the largest multiple of the alphabet size, so every
/// character is equally likely.
fn random_alphabet_code(random: &RandomSource, length: usize) -> Result<String, String> {
    let alphabet = USER_DATA_TRANSFER_CODE_ALPHABET;
    let limit = 256 - 256 % alphabet.len();
    let mut code = String::with_capacity(length);
    let mut bytes = vec![0; length];
    while code.len() < length {
        random(&mut bytes)?;
        for byte in bytes.iter().map(|byte| usize::from(*byte)) {
            if byte < limit && code.len() < length {
                code.push(char::from(alphabet[byte % alphabet.len()]));
            }
        }
    }
    Ok(code)
}

fn fill_cryptographic_random(bytes: &mut [u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        let path =
            CString::new("/dev/urandom").map_err(|_| "random source is unavailable".to_string())?;
        // SAFETY: `path` is a NUL-terminated CString that outlives the call.
        let descriptor = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if descriptor < 0 {
            return Err("random source is unavailable".into());
        }
        let mut offset = 0;
        while offset < bytes.len() {
            // SAFETY: the pointer and length cover the unfilled tail of `bytes`.
            let read = unsafe {
                libc::read(
                    descriptor,
                    bytes[offset..].as_mut_ptr().cast(),
                    (bytes.len() - offset) as libc::size_t,
                )
            };
            if read <= 0 {
                // SAFETY: `descriptor` was opened above and is closed once on this path.
                unsafe { libc::close(descriptor) };
                return Err("random source is unavailable".into());
            }
            offset += read as usize;
        }
        // SAFETY: `descriptor` was opened above and is closed once on this path.
        unsafe { libc::close(descriptor) };
        Ok(())
    }
    #[cfg(windows)]
    {
        // SAFETY: the buffer is writable; flag 2 uses the system RNG without a handle.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                0x00000002,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err("random source is unavailable".into())
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = bytes;
        Err("random source is unavailable".into())
    }
}

#[cfg(windows)]
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        algorithm: *mut std::ffi::c_void,
        buffer: *mut u8,
        length: u32,
        flags: u32,
    ) -> i32;
}

#[derive(Clone)]
pub(crate) struct UserDataTransferService {
    inner: Arc<TransferInner>,
}

struct TransferInner {
    store_dir: PathBuf,
    samples_dir: PathBuf,
    recordings_dir: PathBuf,
    screen_recordings_dir: PathBuf,
    random: RandomSource,
    store_lock: Arc<Mutex<()>>,
    stage_gate: Mutex<()>,
    store_write_barrier: StoreWriteBarrier,
    restore_preflight: Mutex<Option<RestorePreflight>>,
    config: TransferConfig,
    stop: AtomicBool,
    playing: AtomicBool,
    stop_requested: AtomicU8,
    transport_publications: AtomicU64,
    playback_hold: Arc<AtomicBool>,
    export_confirm_ms: AtomicU64,
    fresh_transport_ms: AtomicU64,
    transport_stop_ms: AtomicU64,
    open_lock: Mutex<()>,
    state: Mutex<TransferState>,
    restore_worker: Mutex<Option<JoinHandle<()>>>,
    server: Mutex<Option<JoinHandle<()>>>,
}

impl TransferInner {
    fn dirs(&self) -> UserDataDirs<'_> {
        UserDataDirs {
            store: &self.store_dir,
            samples: &self.samples_dir,
            recordings: &self.recordings_dir,
            screen_recordings: &self.screen_recordings_dir,
        }
    }

    fn export_confirm_lifetime(&self) -> Duration {
        Duration::from_millis(self.export_confirm_ms.load(Ordering::Relaxed))
    }

    fn transport_stop_wait(&self) -> Duration {
        Duration::from_millis(self.transport_stop_ms.load(Ordering::Relaxed))
    }

    fn fresh_transport_wait(&self) -> Duration {
        Duration::from_millis(self.fresh_transport_ms.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Copy)]
struct TransferConfig {
    bind: SocketAddr,
    network: TransferNetworkSource,
    loopback_peer: bool,
}

#[derive(Clone, Copy)]
enum TransferNetworkSource {
    RegularWlan0,
    #[cfg(test)]
    Fixed(RegularWlan0Ipv4),
    #[cfg(test)]
    Unavailable,
}

struct TransferState {
    /// The open session, none while the service is closed.
    session: Option<OpenSession>,
    /// When the backup or upload being served started.
    request_in_flight: Option<Instant>,
    request_identity: Option<TransferIdentity>,
    runtime_statuses: VecDeque<QueuedRuntimeStatus>,
    restore: RestoreState,
    export: ExportGate,
}

/// What an open session serves under: its code, where it listens, and until when it takes new
/// requests.
struct OpenSession {
    code: String,
    endpoint: SocketAddr,
    network: RegularWlan0Ipv4,
    expires_at: Instant,
    auth_failures: u8,
    /// Stop service came while a backup or upload ran and waits for Main or Back.
    stop_asked: bool,
}

#[derive(Clone)]
struct TransferIdentity {
    request_id: String,
    revision: Option<u64>,
}

struct QueuedRuntimeStatus {
    result: RuntimeStoreResult,
    identity: TransferIdentity,
}

enum RestoreState {
    None,
    Pending(Box<PendingRestore>),
    Restoring {
        session: String,
    },
    Finished {
        session: String,
        outcome: RestoreOutcome,
    },
}

/// How a restore ended, as `GET /restore/status` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestoreOutcome {
    Restored,
    BlockedRecordingActive,
    BlockedEarlierRestore,
    Failed,
    Cancelled,
    TimedOut,
}

impl RestoreOutcome {
    fn wire_name(self) -> &'static str {
        match self {
            Self::Restored => "restored",
            Self::BlockedRecordingActive => "blocked_recording_active",
            Self::BlockedEarlierRestore => "blocked_earlier_restore",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
        }
    }
}

struct PendingRestore {
    session: String,
    staged: StagedRestore,
    expires_at: Instant,
}

impl UserDataTransferService {
    pub(crate) fn production(
        store_dir: PathBuf,
        samples_dir: PathBuf,
        random: RandomSource,
        store_lock: Arc<Mutex<()>>,
    ) -> Self {
        Self::new(
            store_dir,
            samples_dir,
            default_recordings_dir(),
            default_screen_recordings_dir(),
            random,
            store_lock,
            TransferConfig {
                bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), TRANSFER_PORT),
                network: TransferNetworkSource::RegularWlan0,
                loopback_peer: false,
            },
        )
    }

    #[cfg(test)]
    pub(crate) fn test(store_dir: PathBuf, samples_dir: PathBuf, random: RandomSource) -> Self {
        Self::test_with_store_lock(store_dir, samples_dir, random, Arc::new(Mutex::new(())))
    }

    #[cfg(test)]
    pub(crate) fn test_with_store_lock(
        store_dir: PathBuf,
        samples_dir: PathBuf,
        random: RandomSource,
        store_lock: Arc<Mutex<()>>,
    ) -> Self {
        let parent = store_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(
            store_dir,
            samples_dir,
            parent.join("recordings"),
            parent.join("screen-recordings"),
            random,
            store_lock,
            TransferConfig {
                bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                network: TransferNetworkSource::Fixed(RegularWlan0Ipv4 {
                    address: Ipv4Addr::LOCALHOST,
                    netmask: Ipv4Addr::new(255, 0, 0, 0),
                }),
                loopback_peer: true,
            },
        )
    }

    fn new(
        store_dir: PathBuf,
        samples_dir: PathBuf,
        recordings_dir: PathBuf,
        screen_recordings_dir: PathBuf,
        random: RandomSource,
        store_lock: Arc<Mutex<()>>,
        config: TransferConfig,
    ) -> Self {
        restore_space::remove_leftover_transfer_files(&store_dir);
        Self {
            inner: Arc::new(TransferInner {
                store_dir,
                samples_dir,
                recordings_dir,
                screen_recordings_dir,
                random,
                store_lock,
                stage_gate: Mutex::new(()),
                store_write_barrier: StoreWriteBarrier::new(),
                restore_preflight: Mutex::new(None),
                config,
                stop: AtomicBool::new(false),
                playing: AtomicBool::new(false),
                stop_requested: AtomicU8::new(export_gate::STOP_NONE),
                transport_publications: AtomicU64::new(0),
                playback_hold: Arc::new(AtomicBool::new(false)),
                export_confirm_ms: AtomicU64::new(EXPORT_CONFIRM_LIFETIME.as_millis() as u64),
                fresh_transport_ms: AtomicU64::new(
                    export_gate::FRESH_TRANSPORT_WAIT.as_millis() as u64
                ),
                transport_stop_ms: AtomicU64::new(
                    export_gate::TRANSPORT_STOP_WAIT.as_millis() as u64
                ),
                open_lock: Mutex::new(()),
                state: Mutex::new(TransferState {
                    session: None,
                    request_in_flight: None,
                    request_identity: None,
                    runtime_statuses: VecDeque::new(),
                    restore: RestoreState::None,
                    export: ExportGate::Idle,
                }),
                restore_worker: Mutex::new(None),
                server: Mutex::new(None),
            }),
        }
    }
}

mod barrier;
mod export_gate;
mod http;
mod http_protocol;
mod restore_space;
mod restore_worker;
mod session;

pub(crate) use barrier::{RestorePreflight, StoreWriteBarrier};
pub(crate) use export_gate::TransportStop;
use export_gate::{ExportGate, PlaybackHold, EXPORT_CONFIRM_LIFETIME};
use session::{
    queue_runtime_status, queue_transfer_status, revoke_inner, ACCEPT_POLL, IO_TIMEOUT,
    MAX_AUTH_FAILURES, MAX_HEADER_BYTES, REQUEST_HEAD_DEADLINE, RESTORE_CONFIRM_LIFETIME,
    TRANSFER_PORT,
};

fn remove_stage(staged: &StagedRestore) {
    remove_stage_root(&staged.root);
}

fn remove_stage_root(path: &Path) {
    let _ = fs::remove_dir_all(path);
}

#[cfg(test)]
mod close_race_tests;
#[cfg(test)]
mod export_gate_hold_tests;
#[cfg(test)]
mod export_gate_stop_tests;
#[cfg(test)]
mod export_gate_test_support;
#[cfg(test)]
mod export_gate_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod released_backup_tests;
#[cfg(test)]
mod restore_tests;
#[cfg(test)]
mod session_lifetime_tests;
#[cfg(test)]
mod stop_question_tests;
#[cfg(test)]
mod tests;

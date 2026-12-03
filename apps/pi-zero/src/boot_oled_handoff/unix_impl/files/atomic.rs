use super::*;

#[cfg(test)]
use crate::validated_runtime_dir::{set_publish_fault, PublishStage};
#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static ATOMIC_FAILURE: Cell<u8> = const { Cell::new(0) };
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) enum AtomicFailure {
    Write = 1,
    Sync = 2,
    Rename = 3,
    StatusWrite = 4,
    FatalWrite = 5,
    FatalAndStatusWrite = 6,
}

#[cfg(test)]
pub(crate) fn inject_atomic_failure(failure: AtomicFailure) {
    ATOMIC_FAILURE.with(|value| value.set(failure as u8));
    set_publish_fault(injected_failure);
}

#[cfg(test)]
fn injected_failure(name: &str, stage: PublishStage) -> bool {
    let failure = match stage {
        PublishStage::Write => AtomicFailure::Write,
        PublishStage::Sync => AtomicFailure::Sync,
        PublishStage::Rename => AtomicFailure::Rename,
    };
    ATOMIC_FAILURE.with(|value| {
        let targeted_failure = match name {
            STATUS_NAME => AtomicFailure::StatusWrite,
            FATAL_NAME => AtomicFailure::FatalWrite,
            _ => failure,
        };
        if value.get() == AtomicFailure::FatalAndStatusWrite as u8
            && (name == STATUS_NAME || name == FATAL_NAME)
        {
            value.set(if name == FATAL_NAME {
                AtomicFailure::StatusWrite as u8
            } else {
                AtomicFailure::FatalWrite as u8
            });
            return true;
        }
        if value.get() == failure as u8 || value.get() == targeted_failure as u8 {
            value.set(0);
            true
        } else {
            false
        }
    })
}

pub(super) fn atomic_write(
    directory: &HandoffDirectory,
    name: &str,
    mode: u32,
    bytes: &[u8],
    max: usize,
    no_replace: bool,
) -> Result<bool, String> {
    if bytes.len() > max {
        return Err(format!("OLED handoff {name} exceeds {max} bytes"));
    }
    let temp = format!(".{name}.tmp-{}", random_request_id()?);
    directory
        .dir
        .publish(name, &temp, mode, bytes, !no_replace)
        .map_err(|error| format!("cannot publish OLED handoff {name}: {error}"))
}

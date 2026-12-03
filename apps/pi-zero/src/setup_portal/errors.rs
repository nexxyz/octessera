use crate::validated_runtime_dir::RuntimeFileErrorKind;
use playback_runtime::RuntimeSetupPortalErrorCode;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SetupPortalFailureKind {
    AlreadyRunning,
    Permission,
    Malformed,
    Unsafe,
    Unavailable,
    Operation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SetupPortalFailure {
    pub(crate) kind: SetupPortalFailureKind,
}

impl SetupPortalFailure {
    pub(crate) fn from_file(error: RuntimeFileErrorKind) -> Self {
        Self {
            kind: match error {
                RuntimeFileErrorKind::Missing => SetupPortalFailureKind::Unavailable,
                RuntimeFileErrorKind::Exists => SetupPortalFailureKind::AlreadyRunning,
                RuntimeFileErrorKind::Permission => SetupPortalFailureKind::Permission,
                RuntimeFileErrorKind::Unsafe => SetupPortalFailureKind::Unsafe,
                RuntimeFileErrorKind::Oversized => SetupPortalFailureKind::Malformed,
                RuntimeFileErrorKind::Io => SetupPortalFailureKind::Operation,
                RuntimeFileErrorKind::Published => SetupPortalFailureKind::Operation,
            },
        }
    }

    pub(crate) fn internal() -> Self {
        Self {
            kind: SetupPortalFailureKind::Operation,
        }
    }

    pub(crate) fn already_running() -> Self {
        Self {
            kind: SetupPortalFailureKind::AlreadyRunning,
        }
    }

    pub(crate) fn malformed() -> Self {
        Self {
            kind: SetupPortalFailureKind::Malformed,
        }
    }

    pub(crate) fn unavailable() -> Self {
        Self {
            kind: SetupPortalFailureKind::Unavailable,
        }
    }

    pub(crate) fn setup_error_code(&self) -> RuntimeSetupPortalErrorCode {
        match self.kind {
            SetupPortalFailureKind::Unavailable => RuntimeSetupPortalErrorCode::Unavailable,
            SetupPortalFailureKind::Malformed | SetupPortalFailureKind::Unsafe => {
                RuntimeSetupPortalErrorCode::InvalidPayload
            }
            SetupPortalFailureKind::AlreadyRunning
            | SetupPortalFailureKind::Permission
            | SetupPortalFailureKind::Operation => RuntimeSetupPortalErrorCode::OperationFailed,
        }
    }

    pub(crate) fn is_already_running(&self) -> bool {
        self.kind == SetupPortalFailureKind::AlreadyRunning
    }
}

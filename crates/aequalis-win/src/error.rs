use windows::core::Error as Win32Error;

#[derive(Debug, thiserror::Error)]
pub enum WinError {
    #[error("Windows API 0x{code:08X}: {message}")]
    Api { code: u32, message: String },
    #[error("process {pid} not found")]
    NotFound { pid: u32 },
    #[error("process {pid} was restarted (start time changed)")]
    StaleTarget { pid: u32 },
    #[error("access denied for process {pid}")]
    AccessDenied { pid: u32 },
    #[error("process {pid} is critical and cannot be changed")]
    Critical { pid: u32 },
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

impl WinError {
    pub fn from_win32(pid: u32, err: Win32Error) -> Self {
        let code = err.code().0 as u32;
        if code & 0xFFFF == 5 {
            return Self::AccessDenied { pid };
        }
        if code & 0xFFFF == 87 {
            return Self::NotFound { pid };
        }
        Self::Api {
            code,
            message: err.message(),
        }
    }

    /// Stable code for the IPC error envelope.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AccessDenied { .. } => aequalis_ipc::error_code::ACCESS_DENIED,
            Self::NotFound { .. } => aequalis_ipc::error_code::NOT_FOUND,
            Self::StaleTarget { .. } => aequalis_ipc::error_code::STALE_TARGET,
            Self::Critical { .. } => aequalis_ipc::error_code::CRITICAL_PROCESS,
            Self::Unsupported(_) => aequalis_ipc::error_code::UNSUPPORTED,
            Self::Api { .. } | Self::Other(_) => aequalis_ipc::error_code::INTERNAL,
        }
    }
}

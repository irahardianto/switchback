//! Typed error definitions for the pure Switchback sports-science engine.

use switchback_domain::DomainError;

/// Errors returned by deterministic engine validation, archive extraction, and FIT parsing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    /// Input byte slice was empty.
    #[error("input payload cannot be empty")]
    EmptyPayload,

    /// Input archive bytes were malformed or unrecognized.
    #[error("invalid archive format: {0}")]
    InvalidArchive(String),

    /// ZIP archive failed a safety invariant (e.g., excessive compression ratio or symlink).
    #[error("zip archive rejected for safety: {0}")]
    ZipSafetyViolation(String),

    /// ZIP archive exceeded the allowed compressed input size.
    #[error("zip archive exceeds maximum compressed size of {max_bytes} bytes")]
    CompressedSizeExceeded {
        /// Maximum permitted compressed size in bytes.
        max_bytes: usize,
    },

    /// ZIP archive exceeded the allowed uncompressed output size.
    #[error("zip archive exceeds maximum uncompressed size of {max_bytes} bytes")]
    ZipBombExceeded {
        /// Maximum permitted uncompressed size in bytes.
        max_bytes: u64,
    },

    /// ZIP archive contained more entries than the safety cap permits.
    #[error("zip archive contains too many entries (max {max_entries})")]
    TooManyZipEntries {
        /// Maximum permitted archive entry count.
        max_entries: usize,
    },

    /// ZIP entry used a compression method outside the deflate/stored allowlist.
    #[error("zip archive contains unsupported compression method: {method}")]
    UnsupportedCompression {
        /// Human-readable compression method identifier.
        method: String,
    },

    /// ZIP entry path attempted directory traversal or used disallowed path syntax.
    #[error("zip archive contains invalid or unsafe entry path: {path}")]
    UnsafeZipPath {
        /// Rejected raw entry path.
        path: String,
    },

    /// ZIP archive contained zero `.fit` files.
    #[error("zip archive does not contain a .fit file")]
    MissingFitEntry,

    /// ZIP archive contained multiple `.fit` files when exactly one is required.
    #[error("zip archive contains {count} .fit files; expected exactly 1")]
    MultipleFitEntries {
        /// Count of `.fit` files discovered in the archive.
        count: usize,
    },

    /// Binary FIT decoding failed or lacked required activity metadata.
    #[error("FIT parse failed: {0}")]
    FitParseFailed(String),

    /// A chunk of columnar telemetry exceeded Firestore's document size safety guard.
    #[error("stream chunk exceeds Firestore safety budget ({actual_bytes} > {max_bytes} bytes)")]
    ChunkBudgetExceeded {
        /// Measured or estimated serialized chunk size in bytes.
        actual_bytes: usize,
        /// Configured hard safety budget in bytes.
        max_bytes: usize,
    },

    /// Propagated validation error from canonical domain constructors.
    #[error(transparent)]
    Domain(#[from] DomainError),
}

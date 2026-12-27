/// Errors raised by the mask foundation. Every failure mode the renderer can
/// recover from is represented; callers decide whether to fall back or abort.
#[derive(Debug, thiserror::Error)]
pub enum MaskError {
    #[error("unsupported mask operation: {0}")]
    UnsupportedOperation(String),

    #[error("invalid matte: {0}")]
    InvalidMatte(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("duplicate mask asset: {0}")]
    DuplicateAsset(String),

    #[error("unknown mask asset: {0}")]
    UnknownAsset(String),

    #[error("mask asset is still bound to effects: {0}")]
    AssetInUse(String),

    #[error("unknown matte set: {0}")]
    UnknownMatteSet(String),

    #[error("missing matte frame: set '{set_id}' at {pts_us}us (policy: fail)")]
    MissingMatte { set_id: String, pts_us: i64 },
}

/// Result alias used throughout the crate.
pub type MaskResult<T> = Result<T, MaskError>;

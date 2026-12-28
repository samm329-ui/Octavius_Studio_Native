pub mod capabilities;
pub mod effect_backends;
pub mod error;
pub mod export_config;
pub mod handshake;
pub mod messages;
pub mod perf;
pub mod perf_decoder;
pub mod perf_decoder_attribution;
pub mod perf_import;
pub mod rendering_profile;
pub mod resource_pressure;
pub mod snapshot;
pub mod typed_value;
pub mod vram;

/// Protocol version — incremented on breaking changes.
pub const PROTOCOL_VERSION: &str = "1.0";

/// Current schema version supported by this runtime.
pub const CURRENT_SCHEMA: u32 = 1;

/// All schema versions this runtime supports.
pub const SUPPORTED_SCHEMAS: &[u32] = &[1];

/// Capability string constants.
pub mod capability {
    pub const EXPORT_SUBMIT: &str = "export.submit";
    pub const EXPORT_CANCEL: &str = "export.cancel";
    pub const CPU_RENDER: &str = "cpu_render";
    pub const GPU_ACCELERATION: &str = "gpu_acceleration";
    pub const HW_ENCODING: &str = "hw_encoding";
    // Connector (stable public API — consumed by future Premiere/Resolve plugins)
    pub const CONNECTOR_PACKAGE_SUBMIT: &str = "connector.package.submit";
    pub const CONNECTOR_BAKE_SUBMIT: &str = "connector.bake.submit";
    pub const ALPHA_RENDER: &str = "alpha_render";
}

/// Status-Capability Invariants
///
/// | Status       | ExportSubmit | ExportCancel | CpuRender       |
/// |--------------|--------------|--------------|-----------------|
/// | Ready        | ✅           | ✅           | if no GPU       |
/// | WarmingUp    | ❌           | ❌           | ❌              |
/// | Busy         | ❌           | ❌           | ❌              |
/// | Degraded     | ✅           | ✅           | ✅              |
/// | Unavailable  | ❌           | ❌           | ❌              |
pub mod invariants {
    pub fn is_capability_valid(status: &str, capability: &str) -> bool {
        match (status, capability) {
            ("ready", "export.submit") => true,
            ("ready", "export.cancel") => true,
            ("degraded", _) => true,
            _ => false,
        }
    }
}

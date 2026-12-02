/*! Binario `sentinela`: la puerta única del agente. La lógica vive en los otros crates. */
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

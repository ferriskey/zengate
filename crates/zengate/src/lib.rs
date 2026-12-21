#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub use zengate_types as types;

#[cfg(feature = "pdp")]
pub use zengate_pdp as pdp;

#[cfg(feature = "cedar")]
pub use zengate_cedar as cedar;

#[cfg(feature = "client")]
pub use zengate_client as client;

#[cfg(feature = "axum")]
pub use zengate_axum as axum;

#[cfg(feature = "mcp")]
pub use zengate_mcp as mcp;

#[cfg(feature = "conformance")]
pub use zengate_conformance as conformance;

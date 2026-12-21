#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod client;
mod error;
mod token;
mod transport;

pub use client::{Client, Endpoints, Limits};
pub use error::ClientError;
pub use token::BearerToken;
#[cfg(feature = "reqwest")]
pub use transport::reqwest::ReqwestTransport;
pub use transport::{Transport, TransportError};
pub use zengate_types as types;

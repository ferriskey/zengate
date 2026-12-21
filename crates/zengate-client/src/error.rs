use http::StatusCode;
use thiserror::Error;
use zengate_types::MetadataError;

use crate::transport::TransportError;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("transport failed")]
    Transport(#[from] TransportError),
    #[error("pdp answered {status}")]
    Status { status: StatusCode, body: String },
    #[error("pdp answered with content type {0:?}, expected application/json")]
    ContentType(Option<String>),
    #[error("pdp response is larger than {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error("pdp response is not valid json for this api")]
    Decode(#[source] serde_json::Error),
    #[error("request could not be encoded")]
    Encode(#[source] serde_json::Error),
    #[error("pdp metadata is invalid")]
    Metadata(#[from] MetadataError),
    #[error("pdp does not advertise the {0} endpoint")]
    Unsupported(&'static str),
    #[error("pdp returned {returned} decisions for {requested} evaluations")]
    DecisionCount { requested: usize, returned: usize },
    #[error("search did not finish within {limit} pages")]
    TooManyPages { limit: usize },
    #[error("pdp returned a page token it was already sent")]
    RepeatedPageToken,
    #[error("search returned more than {limit} results")]
    TooManyResults { limit: usize },
    #[error("invalid request: {0}")]
    InvalidRequest(String),
}

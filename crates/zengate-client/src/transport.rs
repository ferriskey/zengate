use std::error::Error;
use std::fmt;
use std::future::Future;

use bytes::Bytes;
use http::{Request, Response};

pub struct TransportError(Box<dyn Error + Send + Sync + 'static>);

impl TransportError {
    pub fn new(error: impl Error + Send + Sync + 'static) -> Self {
        Self(Box::new(error))
    }
}

impl fmt::Debug for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl Error for TransportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.0.as_ref())
    }
}

pub trait Transport: Send + Sync {
    fn send(
        &self,
        request: Request<Bytes>,
        max_response_bytes: usize,
    ) -> impl Future<Output = Result<Response<Bytes>, TransportError>> + Send;
}

#[cfg(feature = "reqwest")]
pub(crate) mod reqwest {
    use std::time::Duration;

    use bytes::{Bytes, BytesMut};
    use http::{Request, Response};

    use super::{Transport, TransportError};

    #[derive(Debug, thiserror::Error)]
    #[error("response body exceeds {0} bytes")]
    struct BodyTooLarge(usize);

    #[derive(Debug, Clone)]
    pub struct ReqwestTransport {
        client: reqwest::Client,
    }

    impl ReqwestTransport {
        pub fn new() -> Result<Self, TransportError> {
            Self::with_timeout(Duration::from_secs(5))
        }

        pub fn with_timeout(timeout: Duration) -> Result<Self, TransportError> {
            Self::with_builder(reqwest::Client::builder(), timeout)
        }

        pub fn with_builder(
            builder: reqwest::ClientBuilder,
            timeout: Duration,
        ) -> Result<Self, TransportError> {
            let client = builder
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(timeout)
                .build()
                .map_err(TransportError::new)?;
            Ok(Self { client })
        }
    }

    impl Transport for ReqwestTransport {
        async fn send(
            &self,
            request: Request<Bytes>,
            max_response_bytes: usize,
        ) -> Result<Response<Bytes>, TransportError> {
            let request = reqwest::Request::try_from(request).map_err(TransportError::new)?;
            let mut response = self
                .client
                .execute(request)
                .await
                .map_err(TransportError::new)?;
            let mut builder = Response::builder().status(response.status());
            for (name, value) in response.headers() {
                builder = builder.header(name, value);
            }
            let mut body = BytesMut::new();
            while let Some(chunk) = response.chunk().await.map_err(TransportError::new)? {
                if body.len() + chunk.len() > max_response_bytes {
                    return Err(TransportError::new(BodyTooLarge(max_response_bytes)));
                }
                body.extend_from_slice(&chunk);
            }
            builder.body(body.freeze()).map_err(TransportError::new)
        }
    }
}

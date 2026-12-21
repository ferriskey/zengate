use axum::extract::{MatchedPath, RawPathParams};
use http::request::Parts;
use http::{Extensions, HeaderMap, Method, Uri};
use zengate_types::EvaluationRequest;

#[derive(Debug)]
pub struct RequestView<'a> {
    parts: &'a Parts,
    params: Option<&'a RawPathParams>,
}

impl<'a> RequestView<'a> {
    pub(crate) fn new(parts: &'a Parts, params: Option<&'a RawPathParams>) -> Self {
        Self { parts, params }
    }

    pub fn method(&self) -> &'a Method {
        &self.parts.method
    }

    pub fn uri(&self) -> &'a Uri {
        &self.parts.uri
    }

    pub fn headers(&self) -> &'a HeaderMap {
        &self.parts.headers
    }

    pub fn extensions(&self) -> &'a Extensions {
        &self.parts.extensions
    }

    pub fn matched_path(&self) -> Option<&'a str> {
        self.parts
            .extensions
            .get::<MatchedPath>()
            .map(MatchedPath::as_str)
    }

    pub fn param(&self, name: &str) -> Option<&'a str> {
        self.params?
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value))
    }
}

pub trait Mapper: Send + Sync + 'static {
    fn map(&self, request: &RequestView<'_>) -> Option<EvaluationRequest>;
}

impl<F> Mapper for F
where
    F: Fn(&RequestView<'_>) -> Option<EvaluationRequest> + Send + Sync + 'static,
{
    fn map(&self, request: &RequestView<'_>) -> Option<EvaluationRequest> {
        self(request)
    }
}

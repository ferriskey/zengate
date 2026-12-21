use std::fmt;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use http::{HeaderValue, Request, Response, StatusCode};
use serde::Serialize;
use serde_json::{Map, Value, json};
use url::Url;
use zengate_client::{BearerToken, Transport, TransportError};
use zengate_types::{EVALUATION_PATH, EvaluationRequest, PdpMetadata, WELL_KNOWN_PATH};

use crate::spec;

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const REQUEST_ID: &str = "zengate-conformance-6f1d2c";
const UNKNOWN_SUBJECT: &str = "zengate-conformance-unknown-subject-6f1d2c";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Must,
    Should,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", content = "detail", rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    Fail(String),
    Skip(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub section: &'static str,
    pub level: Level,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub pdp: String,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn check(&self, id: &str) -> Option<&Check> {
        self.checks.iter().find(|check| check.id == id)
    }

    pub fn failed_musts(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.level == Level::Must && matches!(check.outcome, Outcome::Fail(_)))
            .count()
    }

    pub fn is_conformant(&self) -> bool {
        self.failed_musts() == 0
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "AuthZEN 1.0 conformance: {}", self.pdp)?;
        for check in &self.checks {
            let (label, detail) = match &check.outcome {
                Outcome::Pass => ("PASS", ""),
                Outcome::Fail(detail) => ("FAIL", detail.as_str()),
                Outcome::Skip(detail) => ("SKIP", detail.as_str()),
            };
            let level = match check.level {
                Level::Must => "MUST",
                Level::Should => "SHOULD",
            };
            write!(f, "{label}  {level:<6}  {:<8}  {}", check.section, check.id)?;
            if detail.is_empty() {
                writeln!(f)?;
            } else {
                writeln!(f, ": {detail}")?;
            }
        }
        let passed = self
            .checks
            .iter()
            .filter(|c| c.outcome == Outcome::Pass)
            .count();
        writeln!(
            f,
            "{passed} passed, {} MUST failed, {} checks",
            self.failed_musts(),
            self.checks.len()
        )
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub token: Option<BearerToken>,
    pub probe: EvaluationRequest,
}

impl Options {
    pub fn new() -> Result<Self, serde_json::Error> {
        Ok(Self {
            token: None,
            probe: serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?,
        })
    }
}

#[derive(Debug, Clone, Default)]
struct Endpoints {
    evaluation: String,
    evaluations: Option<String>,
    search_subject: Option<String>,
    search_resource: Option<String>,
    search_action: Option<String>,
}

#[derive(Debug)]
struct Reply {
    status: StatusCode,
    request_id: Option<String>,
    json: Option<Value>,
}

#[derive(Debug)]
pub struct Harness<T> {
    transport: T,
    identifier: String,
    options: Options,
}

impl<T: Transport> Harness<T> {
    pub fn new(transport: T, identifier: impl Into<String>, options: Options) -> Self {
        Self {
            transport,
            identifier: identifier.into(),
            options,
        }
    }

    pub async fn run(&self) -> Report {
        let mut checks = Vec::new();
        let endpoints = self.metadata_checks(&mut checks).await;
        self.evaluation_checks(&endpoints, &mut checks).await;
        self.evaluations_checks(&endpoints, &mut checks).await;
        self.search_checks(&endpoints, &mut checks).await;
        self.auth_check(&endpoints, &mut checks).await;
        Report {
            pdp: self.identifier.clone(),
            checks,
        }
    }

    async fn metadata_checks(&self, checks: &mut Vec<Check>) -> Endpoints {
        let defaults = self.default_endpoints();
        let metadata = match self.fetch_metadata().await {
            Ok(metadata) => {
                checks.push(pass("metadata.discovery", "9.2", Level::Should));
                metadata
            }
            Err(reason) => {
                checks.push(fail("metadata.discovery", "9.2", Level::Should, reason));
                for (id, section) in [
                    ("metadata.identifier", "9.2.3"),
                    ("transport.https", "11.1"),
                ] {
                    checks.push(skip(id, section, Level::Must, "no metadata"));
                }
                return defaults;
            }
        };
        checks.push(expect(
            "metadata.identifier",
            "9.2.3",
            Level::Must,
            metadata.policy_decision_point == self.identifier,
            || {
                format!(
                    "policy_decision_point is {:?}",
                    metadata.policy_decision_point
                )
            },
        ));
        let urls = [
            Some(self.identifier.as_str()),
            Some(metadata.access_evaluation_endpoint.as_str()),
            metadata.access_evaluations_endpoint.as_deref(),
            metadata.search_subject_endpoint.as_deref(),
            metadata.search_resource_endpoint.as_deref(),
            metadata.search_action_endpoint.as_deref(),
        ];
        let insecure: Vec<&str> = urls
            .into_iter()
            .flatten()
            .filter(|url| !url.starts_with("https://"))
            .collect();
        checks.push(expect(
            "transport.https",
            "11.1",
            Level::Must,
            insecure.is_empty(),
            || format!("not https: {}", insecure.join(", ")),
        ));
        Endpoints {
            evaluation: metadata.access_evaluation_endpoint,
            evaluations: metadata.access_evaluations_endpoint,
            search_subject: metadata.search_subject_endpoint,
            search_resource: metadata.search_resource_endpoint,
            search_action: metadata.search_action_endpoint,
        }
    }

    async fn evaluation_checks(&self, endpoints: &Endpoints, checks: &mut Vec<Check>) {
        let url = endpoints.evaluation.as_str();
        let probe = self.probe_value();

        match self.post(url, &probe, Some(REQUEST_ID)).await {
            Err(reason) => {
                checks.push(fail(
                    "evaluation.decision",
                    "6.2",
                    Level::Must,
                    reason.clone(),
                ));
                checks.push(fail("evaluation.request_id", "10.1.3", Level::Must, reason));
            }
            Ok(reply) => {
                let echoed = reply.request_id.as_deref() == Some(REQUEST_ID);
                checks.push(expect(
                    "evaluation.decision",
                    "6.2",
                    Level::Must,
                    is_decision(&reply),
                    || describe(&reply),
                ));
                checks.push(expect(
                    "evaluation.request_id",
                    "10.1.3",
                    Level::Must,
                    echoed,
                    || format!("X-Request-ID echoed as {:?}", reply.request_id),
                ));
            }
        }

        let mut missing = probe.clone();
        if let Value::Object(map) = &mut missing {
            map.remove("resource");
        }
        checks.push(
            self.expect_status(
                "evaluation.missing_field",
                "10.1.1",
                Level::Must,
                url,
                &missing,
                StatusCode::BAD_REQUEST,
            )
            .await,
        );
        checks.push(
            self.expect_raw_status(
                "evaluation.malformed_json",
                "10.1.1",
                url,
                Bytes::from_static(b"{\"subject\":"),
            )
            .await,
        );

        let mut unknown = probe.clone();
        if let Value::Object(map) = &mut unknown {
            map.insert(
                "zengate_unknown_member".to_owned(),
                json!({ "ignored": true }),
            );
        }
        checks.push(match self.post(url, &unknown, None).await {
            Err(reason) => fail("evaluation.unknown_members", "10.1.1", Level::Must, reason),
            Ok(reply) => expect(
                "evaluation.unknown_members",
                "10.1.1",
                Level::Must,
                is_decision(&reply),
                || describe(&reply),
            ),
        });

        let mut stranger = probe;
        stranger["subject"]["id"] = json!(UNKNOWN_SUBJECT);
        if let Value::Object(subject) = &mut stranger["subject"] {
            subject.remove("properties");
        }
        checks.push(match self.post(url, &stranger, None).await {
            Err(reason) => fail(
                "evaluation.unknown_subject_denied",
                "5.5",
                Level::Should,
                reason,
            ),
            Ok(reply) => {
                let denied = reply.status == StatusCode::OK
                    && reply.json.as_ref().and_then(|body| body.get("decision"))
                        == Some(&json!(false));
                expect(
                    "evaluation.unknown_subject_denied",
                    "5.5",
                    Level::Should,
                    denied,
                    || describe(&reply),
                )
            }
        });
    }

    async fn evaluations_checks(&self, endpoints: &Endpoints, checks: &mut Vec<Check>) {
        let ids = [
            ("evaluations.count", "7.2", Level::Must),
            ("evaluations.single", "7.1", Level::Must),
            ("evaluations.short_circuit", "7.1.2.1", Level::Must),
            ("evaluations.unknown_semantic", "7.1.2.1", Level::Should),
        ];
        let Some(url) = endpoints.evaluations.as_deref() else {
            checks.extend(ids.map(|(id, section, level)| {
                skip(
                    id,
                    section,
                    level,
                    "access_evaluations_endpoint not advertised in metadata",
                )
            }));
            return;
        };
        let probe = self.probe_value();
        let batch = |semantic: Option<&str>| {
            let mut body = Map::new();
            body.insert("subject".to_owned(), probe["subject"].clone());
            body.insert("action".to_owned(), probe["action"].clone());
            if let Some(context) = probe.get("context") {
                body.insert("context".to_owned(), context.clone());
            }
            let item = json!({ "resource": probe["resource"] });
            body.insert("evaluations".to_owned(), json!([item, item, item]));
            if let Some(semantic) = semantic {
                body.insert(
                    "options".to_owned(),
                    json!({ "evaluations_semantic": semantic }),
                );
            }
            Value::Object(body)
        };

        checks.push(match self.post(url, &batch(None), None).await {
            Err(reason) => fail(ids[0].0, ids[0].1, ids[0].2, reason),
            Ok(reply) => {
                let count = decisions(&reply).map(|decisions| decisions.len());
                expect(
                    ids[0].0,
                    ids[0].1,
                    ids[0].2,
                    reply.status == StatusCode::OK && count == Some(3),
                    || describe(&reply),
                )
            }
        });

        checks.push(match self.post(url, &probe, None).await {
            Err(reason) => fail(ids[1].0, ids[1].1, ids[1].2, reason),
            Ok(reply) => expect(ids[1].0, ids[1].1, ids[1].2, is_decision(&reply), || {
                describe(&reply)
            }),
        });

        let mut consistent = Ok(());
        for semantic in ["deny_on_first_deny", "permit_on_first_permit"] {
            match self.post(url, &batch(Some(semantic)), None).await {
                Err(reason) => consistent = Err(reason),
                Ok(reply) => {
                    let ok = reply.status == StatusCode::OK
                        && decisions(&reply)
                            .is_some_and(|decisions| short_circuit_ok(semantic, &decisions, 3));
                    if !ok {
                        consistent = Err(format!("{semantic}: {}", describe(&reply)));
                    }
                }
            }
        }
        checks.push(match consistent {
            Ok(()) => pass(ids[2].0, ids[2].1, ids[2].2),
            Err(reason) => fail(ids[2].0, ids[2].1, ids[2].2, reason),
        });

        checks.push(
            self.expect_status(
                ids[3].0,
                ids[3].1,
                ids[3].2,
                url,
                &batch(Some("zengate_unknown_semantic")),
                StatusCode::BAD_REQUEST,
            )
            .await,
        );
    }

    async fn search_checks(&self, endpoints: &Endpoints, checks: &mut Vec<Check>) {
        let probe = self.probe_value();
        let subject_query = {
            let mut body = probe.clone();
            body["subject"] = json!({ "type": probe["subject"]["type"] });
            body
        };
        let resource_query = {
            let mut body = probe.clone();
            body["resource"] = json!({ "type": probe["resource"]["type"] });
            body
        };
        let action_query = {
            let mut body = probe.clone();
            if let Value::Object(map) = &mut body {
                map.remove("action");
            }
            body
        };
        let searches = [
            (
                "search.subject",
                "8.4",
                &endpoints.search_subject,
                subject_query,
                "type",
            ),
            (
                "search.resource",
                "8.5",
                &endpoints.search_resource,
                resource_query,
                "type",
            ),
            (
                "search.action",
                "8.6",
                &endpoints.search_action,
                action_query,
                "name",
            ),
        ];
        for (id, section, endpoint, body, key) in searches {
            let Some(url) = endpoint.as_deref() else {
                checks.push(skip(
                    id,
                    section,
                    Level::Must,
                    "endpoint not advertised in metadata",
                ));
                continue;
            };
            checks.push(match self.post(url, &body, None).await {
                Err(reason) => fail(id, section, Level::Must, reason),
                Ok(reply) => expect(
                    id,
                    section,
                    Level::Must,
                    search_shape_ok(&reply, key),
                    || describe(&reply),
                ),
            });
        }
    }

    async fn auth_check(&self, endpoints: &Endpoints, checks: &mut Vec<Check>) {
        let (id, section) = ("auth.unauthenticated", "11.3");
        if self.options.token.is_none() {
            checks.push(skip(
                id,
                section,
                Level::Must,
                "no token given, cannot tell an open PDP from a protected one",
            ));
            return;
        }
        let request = self.build(&endpoints.evaluation, &self.probe_value(), None, false);
        checks.push(match self.send(request).await {
            Err(reason) => fail(id, section, Level::Must, reason),
            Ok(reply) => expect(
                id,
                section,
                Level::Must,
                reply.status == StatusCode::UNAUTHORIZED,
                || format!("expected 401 without a token, {}", describe(&reply)),
            ),
        });
    }

    async fn expect_status(
        &self,
        id: &'static str,
        section: &'static str,
        level: Level,
        url: &str,
        body: &Value,
        expected: StatusCode,
    ) -> Check {
        match self.post(url, body, None).await {
            Err(reason) => fail(id, section, level, reason),
            Ok(reply) => expect(id, section, level, reply.status == expected, || {
                format!("expected {expected}, {}", describe(&reply))
            }),
        }
    }

    async fn expect_raw_status(
        &self,
        id: &'static str,
        section: &'static str,
        url: &str,
        body: Bytes,
    ) -> Check {
        let request = self.build_raw(url, body, None, true);
        match self.send(request).await {
            Err(reason) => fail(id, section, Level::Must, reason),
            Ok(reply) => expect(
                id,
                section,
                Level::Must,
                reply.status == StatusCode::BAD_REQUEST,
                || format!("expected 400 Bad Request, {}", describe(&reply)),
            ),
        }
    }

    async fn fetch_metadata(&self) -> Result<PdpMetadata, String> {
        let url = well_known_url(&self.identifier)?;
        let request = Request::get(url.as_str())
            .header(ACCEPT, "application/json")
            .body(Bytes::new())
            .map_err(|error| error.to_string())?;
        let reply = self.send(Ok(request)).await?;
        if reply.status != StatusCode::OK {
            return Err(format!("GET {url}: {}", describe(&reply)));
        }
        let body = reply
            .json
            .ok_or_else(|| format!("GET {url}: body is not JSON"))?;
        serde_json::from_value(body).map_err(|error| format!("GET {url}: {error}"))
    }

    async fn post(
        &self,
        url: &str,
        body: &Value,
        request_id: Option<&str>,
    ) -> Result<Reply, String> {
        let request = self.build(url, body, request_id, true);
        self.send(request).await
    }

    fn build(
        &self,
        url: &str,
        body: &Value,
        request_id: Option<&str>,
        authenticated: bool,
    ) -> Result<Request<Bytes>, String> {
        let bytes = serde_json::to_vec(body).map_err(|error| error.to_string())?;
        self.build_raw(url, Bytes::from(bytes), request_id, authenticated)
    }

    fn build_raw(
        &self,
        url: &str,
        body: Bytes,
        request_id: Option<&str>,
        authenticated: bool,
    ) -> Result<Request<Bytes>, String> {
        let mut builder = Request::post(url)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json");
        if let Some(request_id) = request_id {
            builder = builder.header("x-request-id", request_id);
        }
        if let (true, Some(token)) = (authenticated, &self.options.token) {
            let mut value = HeaderValue::from_str(&format!("Bearer {}", token.expose_secret()))
                .map_err(|_| "token is not a valid header value".to_owned())?;
            value.set_sensitive(true);
            builder = builder.header(AUTHORIZATION, value);
        }
        builder.body(body).map_err(|error| error.to_string())
    }

    async fn send(&self, request: Result<Request<Bytes>, String>) -> Result<Reply, String> {
        let request = request?;
        let target = format!("{} {}", request.method(), request.uri());
        let response = self
            .transport
            .send(request, MAX_RESPONSE_BYTES)
            .await
            .map_err(|error| format!("{target}: {error}"))?;
        Ok(reply(response))
    }

    fn probe_value(&self) -> Value {
        serde_json::to_value(&self.options.probe).unwrap_or(Value::Null)
    }

    fn default_endpoints(&self) -> Endpoints {
        let base = self.identifier.trim_end_matches('/');
        Endpoints {
            evaluation: format!("{base}{EVALUATION_PATH}"),
            ..Endpoints::default()
        }
    }
}

pub fn well_known_url(identifier: &str) -> Result<Url, String> {
    let mut url = Url::parse(identifier).map_err(|error| format!("{identifier}: {error}"))?;
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&format!("{WELL_KNOWN_PATH}{path}"));
    Ok(url)
}

fn reply(response: Response<Bytes>) -> Reply {
    let (parts, body) = response.into_parts();
    let is_json = parts
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
    Reply {
        status: parts.status,
        request_id: parts
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
        json: is_json
            .then(|| serde_json::from_slice(&body).ok())
            .flatten(),
    }
}

fn describe(reply: &Reply) -> String {
    match &reply.json {
        Some(body) => {
            let mut text = body.to_string();
            text.truncate(200);
            format!("got {} {text}", reply.status)
        }
        None => format!("got {} without a JSON body", reply.status),
    }
}

fn is_decision(reply: &Reply) -> bool {
    reply.status == StatusCode::OK
        && reply
            .json
            .as_ref()
            .and_then(|body| body.get("decision"))
            .is_some_and(Value::is_boolean)
}

fn decisions(reply: &Reply) -> Option<Vec<bool>> {
    reply
        .json
        .as_ref()?
        .get("evaluations")?
        .as_array()?
        .iter()
        .map(|item| item.get("decision").and_then(Value::as_bool))
        .collect()
}

fn short_circuit_ok(semantic: &str, decisions: &[bool], requested: usize) -> bool {
    let Some((last, before)) = decisions.split_last() else {
        return false;
    };
    let stop_on = semantic == "permit_on_first_permit";
    decisions.len() <= requested
        && before.iter().all(|decision| *decision != stop_on)
        && (decisions.len() == requested || *last == stop_on)
}

fn search_shape_ok(reply: &Reply, key: &str) -> bool {
    let Some(body) = reply
        .json
        .as_ref()
        .filter(|_| reply.status == StatusCode::OK)
    else {
        return false;
    };
    let results_ok = body
        .get("results")
        .and_then(Value::as_array)
        .is_some_and(|results| {
            results
                .iter()
                .all(|item| item.get(key).is_some_and(Value::is_string))
        });
    let page_ok = match body.get("page") {
        None => true,
        Some(page) => page.get("next_token").is_none_or(Value::is_string),
    };
    results_ok && page_ok
}

fn pass(id: &'static str, section: &'static str, level: Level) -> Check {
    Check {
        id,
        section,
        level,
        outcome: Outcome::Pass,
    }
}

fn fail(id: &'static str, section: &'static str, level: Level, reason: String) -> Check {
    Check {
        id,
        section,
        level,
        outcome: Outcome::Fail(reason),
    }
}

fn skip(id: &'static str, section: &'static str, level: Level, reason: &str) -> Check {
    Check {
        id,
        section,
        level,
        outcome: Outcome::Skip(reason.to_owned()),
    }
}

fn expect(
    id: &'static str,
    section: &'static str,
    level: Level,
    ok: bool,
    reason: impl FnOnce() -> String,
) -> Check {
    if ok {
        pass(id, section, level)
    } else {
        fail(id, section, level, reason())
    }
}

#[derive(Debug, Clone)]
pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    pub fn new(allow_http: bool, timeout: Duration) -> Result<Self, TransportError> {
        let client = reqwest::Client::builder()
            .https_only(!allow_http)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(timeout)
            .build()
            .map_err(TransportError::new)?;
        Ok(Self { client })
    }
}

impl Transport for HttpTransport {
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

#[derive(Debug)]
struct BodyTooLarge(usize);

impl fmt::Display for BodyTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "response body exceeds {} bytes", self.0)
    }
}

impl std::error::Error for BodyTooLarge {}

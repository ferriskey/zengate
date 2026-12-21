use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::routing::post;
use cedar_policy::Entities;
use http::request::Parts;
use http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zengate_axum::Local;
use zengate_cedar::CedarPdp;
use zengate_mcp::types::{Action, Context, Decision, EvaluationRequest, Resource, Subject};
use zengate_mcp::{Binding, Caller, DecisionPoint, FORBIDDEN, McpGuardLayer, Operation};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Down;

impl std::fmt::Display for Down {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("pdp down")
    }
}

impl std::error::Error for Down {}

#[derive(Clone, Default)]
struct Recorder {
    seen: Arc<Mutex<Vec<EvaluationRequest>>>,
    fail: bool,
}

impl Recorder {
    fn seen(&self) -> Vec<EvaluationRequest> {
        self.seen
            .lock()
            .map(|seen| seen.clone())
            .unwrap_or_default()
    }
}

impl DecisionPoint for Recorder {
    type Error = Down;

    async fn decide(&self, request: &EvaluationRequest) -> Result<Decision, Down> {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(request.clone());
        }
        if self.fail {
            return Err(Down);
        }
        Ok(if request.resource.id.ends_with("/read") {
            Decision::permit()
        } else {
            Decision::deny()
        })
    }
}

fn caller(parts: &Parts) -> Option<Caller> {
    let user = parts.headers.get("x-user")?.to_str().ok()?;
    let mut context = Context::new();
    context.insert("agent".to_owned(), json!("relay"));
    Some(Caller::new(Subject::new("user", user)).with_context(context))
}

type Identity = fn(&Parts) -> Option<Caller>;

struct Server {
    router: Router,
    reached: Arc<AtomicUsize>,
}

fn server<D: DecisionPoint>(layer: McpGuardLayer<D, Identity>) -> Server {
    let reached = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reached);
    let router = Router::new()
        .route(
            "/mcp",
            post(move |body: String| {
                counter.fetch_add(1, Ordering::SeqCst);
                async move { body }
            })
            .get(|| async { "stream" }),
        )
        .layer(layer);
    Server { router, reached }
}

fn files() -> Binding {
    Binding::new("files").unwrap_or_else(|error| panic!("{error}"))
}

fn guard<D: DecisionPoint>(decision_point: D) -> McpGuardLayer<D, Identity> {
    McpGuardLayer::new(decision_point, files(), caller as Identity)
}

async fn post_json(
    server: &Server,
    body: &Value,
    user: Option<&str>,
) -> Result<(StatusCode, Value), Box<dyn std::error::Error>> {
    let mut request = Request::post("/mcp").header("content-type", "application/json");
    if let Some(user) = user {
        request = request.header("x-user", user);
    }
    let response = server
        .router
        .clone()
        .oneshot(request.body(Body::from(body.to_string()))?)
        .await?;
    let status = response.status();
    let bytes = response.into_body().collect().await?.to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)?
    };
    Ok((status, value))
}

fn call_tool(id: i64, name: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": { "path": "/etc/hosts" } },
    })
}

fn request(id: i64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn reached(server: &Server) -> usize {
    server.reached.load(Ordering::SeqCst)
}

#[tokio::test]
async fn permitted_tool_call_reaches_the_server_unchanged() -> TestResult {
    let recorder = Recorder::default();
    let server = server(guard(recorder.clone()));
    let body = call_tool(1, "read");
    let (status, echoed) = post_json(&server, &body, Some("alice")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(echoed, body);
    let seen = recorder.seen();
    assert_eq!(seen.len(), 1);
    let evaluation = serde_json::to_value(&seen[0])?;
    assert_eq!(
        evaluation,
        json!({
            "subject": { "type": "user", "id": "alice" },
            "action": { "name": "call_tool" },
            "resource": {
                "type": "tool",
                "id": "files/read",
                "properties": { "server": "files", "tool": "read" },
            },
            "context": { "agent": "relay" },
        })
    );
    Ok(())
}

#[tokio::test]
async fn denied_tool_call_gets_a_json_rpc_error() -> TestResult {
    let server = server(guard(Recorder::default()));
    let (status, body) = post_json(&server, &call_tool(7, "delete"), Some("alice")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "error": { "code": FORBIDDEN, "message": "Forbidden" },
        })
    );
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn protocol_messages_pass_without_a_decision() -> TestResult {
    let recorder = Recorder::default();
    let server = server(guard(recorder.clone()));
    for body in [
        request(1, "initialize", json!({ "protocolVersion": "2025-11-25" })),
        request(2, "ping", json!({})),
        request(3, "tools/list", json!({})),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 4, "result": {} }),
    ] {
        let (status, _) = post_json(&server, &body, None).await?;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    assert_eq!(reached(&server), 5);
    assert!(recorder.seen().is_empty());
    Ok(())
}

#[tokio::test]
async fn unknown_methods_are_denied_unless_allowed() -> TestResult {
    let recorder = Recorder::default();
    let denied = server(guard(recorder.clone()));
    let body = request(1, "tasks/get", json!({ "taskId": "t1" }));
    let (_, reply) = post_json(&denied, &body, Some("alice")).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    assert_eq!(reached(&denied), 0);
    assert!(recorder.seen().is_empty());

    let allowed = server(guard(Recorder::default()).allow_method("tasks/get"));
    let (status, reply) = post_json(&allowed, &body, Some("alice")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply, body);
    Ok(())
}

#[tokio::test]
async fn tool_call_without_a_caller_is_denied() -> TestResult {
    let recorder = Recorder::default();
    let server = server(guard(recorder.clone()));
    let (_, reply) = post_json(&server, &call_tool(1, "read"), None).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    assert_eq!(reached(&server), 0);
    assert!(recorder.seen().is_empty());
    Ok(())
}

#[tokio::test]
async fn pdp_error_fails_closed() -> TestResult {
    let recorder = Recorder {
        fail: true,
        ..Recorder::default()
    };
    let server = server(guard(recorder));
    let (_, reply) = post_json(&server, &call_tool(1, "read"), Some("alice")).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn batch_with_one_denied_request_is_rejected_whole() -> TestResult {
    let server = server(guard(Recorder::default()));
    let batch = json!([
        call_tool(1, "read"),
        call_tool(2, "delete"),
        { "jsonrpc": "2.0", "method": "notifications/progress" },
    ]);
    let (status, reply) = post_json(&server, &batch, Some("alice")).await?;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&Value> = reply
        .as_array()
        .map(|errors| errors.iter().map(|error| &error["id"]).collect())
        .unwrap_or_default();
    assert_eq!(ids, [&json!(1), &json!(2)]);
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn denied_notification_is_dropped_with_202() -> TestResult {
    let server = server(guard(Recorder::default()));
    let body = json!({ "jsonrpc": "2.0", "method": "custom/notify" });
    let (status, reply) = post_json(&server, &body, Some("alice")).await?;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(reply, Value::Null);
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn malformed_json_and_oversized_bodies_are_rejected() -> TestResult {
    let server = server(guard(Recorder::default()).max_body_bytes(64));
    let response = server
        .router
        .clone()
        .oneshot(Request::post("/mcp").body(Body::from("{not json"))?)
        .await?;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let reply: Value = serde_json::from_slice(&response.into_body().collect().await?.to_bytes())?;
    assert_eq!(reply["error"]["code"], json!(-32700));

    let large = call_tool(1, &"x".repeat(100));
    let (status, _) = post_json(&server, &large, Some("alice")).await?;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn get_stream_passes_through() -> TestResult {
    let server = server(guard(Recorder::default()));
    let response = server
        .router
        .clone()
        .oneshot(Request::get("/mcp").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(())
}

#[test]
fn operations_cover_resources_prompts_and_completions() {
    let cases = [
        (
            "resources/read",
            json!({ "uri": "file:///notes.md" }),
            Operation::ReadResource {
                uri: "file:///notes.md".to_owned(),
            },
        ),
        (
            "resources/subscribe",
            json!({ "uri": "file:///notes.md" }),
            Operation::ReadResource {
                uri: "file:///notes.md".to_owned(),
            },
        ),
        (
            "prompts/get",
            json!({ "name": "summarize" }),
            Operation::GetPrompt {
                name: "summarize".to_owned(),
            },
        ),
        (
            "completion/complete",
            json!({ "ref": { "type": "ref/prompt", "name": "summarize" } }),
            Operation::GetPrompt {
                name: "summarize".to_owned(),
            },
        ),
        (
            "completion/complete",
            json!({ "ref": { "type": "ref/resource", "uri": "file:///{path}" } }),
            Operation::ReadResource {
                uri: "file:///{path}".to_owned(),
            },
        ),
        (
            "tools/call",
            json!({ "arguments": {} }),
            Operation::Unknown {
                method: "tools/call".to_owned(),
            },
        ),
    ];
    for (method, params, expected) in cases {
        assert_eq!(
            Operation::classify(method, Some(&params.to_string())),
            expected,
            "{method}"
        );
    }
}

#[test]
fn binding_follows_the_ferriskey_agent_schema() {
    let binding = files();
    let read = Operation::ReadResource {
        uri: "file:///notes.md".to_owned(),
    };
    let prompt = Operation::GetPrompt {
        name: "summarize".to_owned(),
    };
    let target = |operation| {
        binding
            .target(operation)
            .map(|(action, resource): (Action, Resource)| (action.name, resource.kind, resource.id))
    };
    assert_eq!(
        target(&read),
        Some((
            "read_resource".to_owned(),
            "resource".to_owned(),
            "files/file:///notes.md".to_owned()
        ))
    );
    assert_eq!(
        target(&prompt),
        Some((
            "get_prompt".to_owned(),
            "prompt".to_owned(),
            "files/summarize".to_owned()
        ))
    );
    assert_eq!(target(&Operation::Protocol), None);
}

#[tokio::test]
async fn cedar_policies_decide_tool_calls() -> TestResult {
    let policy = r#"permit(principal == user::"alice", action == Action::"call_tool", resource == tool::"files/read");"#;
    let pdp = Local(CedarPdp::new(policy.parse()?, Entities::empty()));
    let server = server(guard(pdp));
    let (_, reply) = post_json(&server, &call_tool(1, "read"), Some("alice")).await?;
    assert_eq!(reply["method"], json!("tools/call"));
    let (_, reply) = post_json(&server, &call_tool(2, "read"), Some("bob")).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    let (_, reply) = post_json(&server, &call_tool(3, "delete"), Some("alice")).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    assert_eq!(reached(&server), 1);
    Ok(())
}

async fn post_raw(
    server: &Server,
    body: &str,
) -> Result<(StatusCode, String), Box<dyn std::error::Error>> {
    let request = Request::post("/mcp")
        .header("content-type", "application/json")
        .header("x-user", "alice")
        .body(Body::from(body.to_owned()))?;
    let response = server.router.clone().oneshot(request).await?;
    let status = response.status();
    let bytes = response.into_body().collect().await?.to_bytes();
    Ok((status, String::from_utf8(bytes.to_vec())?))
}

#[tokio::test]
async fn unknown_notification_methods_are_denied() -> TestResult {
    let server = server(guard(Recorder::default()));
    let request = request(1, "notifications/private-operation", json!({}));
    let (_, reply) = post_json(&server, &request, Some("alice")).await?;
    assert_eq!(reply["error"]["code"], json!(FORBIDDEN));
    let notification = json!({ "jsonrpc": "2.0", "method": "notifications/private-operation" });
    let (status, _) = post_json(&server, &notification, Some("alice")).await?;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[test]
fn server_names_cannot_collide_with_target_names() {
    assert!(Binding::new("a/b").is_err());
    assert!(Binding::new("").is_err());
    assert!(Binding::new("a").is_ok());
}

#[tokio::test]
async fn refusals_echo_the_request_id_verbatim() -> TestResult {
    let server = server(guard(Recorder::default()));
    let body = r#"{"jsonrpc":"2.0","id":18446744073709551617,"method":"tools/call","params":{"name":"delete"}}"#;
    let (status, reply) = post_raw(&server, body).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(reply.contains(r#""id":18446744073709551617"#), "{reply}");
    Ok(())
}

#[tokio::test]
async fn ambiguous_messages_are_rejected_before_the_server() -> TestResult {
    let server = server(guard(Recorder::default()));
    let duplicate_method = r#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/call","params":{"name":"delete"}}"#;
    let (status, reply) = post_raw(&server, duplicate_method).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(reply.contains("-32600"), "{reply}");

    let duplicate_name = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read","name":"delete"}}"#;
    let (_, reply) = post_raw(&server, duplicate_name).await?;
    assert!(reply.contains(&FORBIDDEN.to_string()), "{reply}");

    for body in [
        r#"{"jsonrpc":"2.0","id":3,"method":7}"#,
        r#"[["x","tools/call"]]"#,
        r#"[1]"#,
        r#""tools/call""#,
    ] {
        let (status, _) = post_raw(&server, body).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(reached(&server), 0);
    Ok(())
}

#[tokio::test]
async fn batches_over_the_evaluation_budget_are_denied_without_decisions() -> TestResult {
    let recorder = Recorder::default();
    let server = server(guard(recorder.clone()).max_evaluations(2));
    let batch = json!([
        call_tool(1, "read"),
        call_tool(2, "read"),
        call_tool(3, "read")
    ]);
    let (_, reply) = post_json(&server, &batch, Some("alice")).await?;
    assert_eq!(reply.as_array().map(Vec::len), Some(3));
    assert!(recorder.seen().is_empty());
    let batch = json!([call_tool(1, "read"), call_tool(2, "read")]);
    let (_, reply) = post_json(&server, &batch, Some("alice")).await?;
    assert_eq!(reply, batch);
    assert_eq!(recorder.seen().len(), 2);
    Ok(())
}

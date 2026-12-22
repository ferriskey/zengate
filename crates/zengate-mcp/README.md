# zengate-mcp

[OpenID AuthZEN 1.0](https://openid.net/specs/authorization-api-1_0.html)
authorization for [Model Context Protocol](https://modelcontextprotocol.io)
servers on the Streamable HTTP transport.

`McpGuardLayer` sits in front of the MCP endpoint. It reads the JSON-RPC
messages of each `POST`, asks a PDP about every tool call, resource read and
prompt request, and forwards the original bytes only when all of them are
permitted. It does not depend on an MCP SDK, so it works in front of any
server mounted in axum.

## What is authorized

| JSON-RPC method | Action | Resource |
|---|---|---|
| `tools/call` | `call_tool` | `tool`, id `{server}/{name}`, properties `server`, `tool` |
| `resources/read`, `resources/subscribe` | `read_resource` | `resource`, id `{server}/{uri}`, properties `server`, `uri` |
| `prompts/get` | `get_prompt` | `prompt`, id `{server}/{name}`, properties `server`, `name` |
| `completion/complete` | `get_prompt` or `read_resource` | the referenced prompt or resource |

`Binding::new` rejects an empty server name and one that contains `/`, so a
resource id always splits back into one server and one target.

These names follow the FerrisKey agent schema (`FerrisKey::Tool`,
`FerrisKey::Resource`, `FerrisKey::Prompt`, actions `call_tool`,
`read_resource`, `get_prompt`), so a FerrisKey realm can be the PDP as is.

`initialize`, `ping`, `logging/setLevel`, the `*/list` methods,
`resources/unsubscribe`, the client notifications of the protocol
(`initialized`, `cancelled`, `progress`, `roots/list_changed`) and JSON-RPC
responses pass without a decision. Listings are not filtered yet.

## Fail closed

| Case | Reply |
|---|---|
| PDP denies, PDP fails, no caller identified | JSON-RPC error `-32003` `Forbidden` with the request id |
| any other method | same, without calling the PDP; `allow_method` opts a method in |
| batch with one refused request | every request of the batch is refused |
| more than `max_evaluations` (default 100) decisions in one message | every request is refused, the PDP is not called |
| refused notification | `202 Accepted`, dropped |
| body is not JSON | `400` with JSON-RPC error `-32700` |
| a message is not an object, `method` is not a string, or `id`, `method` or `params` (`name`, `uri`, `ref`) appear twice | `400` with JSON-RPC error `-32600` |
| body over `max_body_bytes` (default 4 MiB) | `413` |
| body cannot be read | `400` |

Refusals echo the request id byte for byte. Rejecting duplicate keys keeps the
guard and the MCP server from reading two different operations out of the same
bytes.

`GET` and `DELETE` (server stream, session end) pass through. A permitted
`resources/subscribe` only admits that request: the MCP server owns the session
and must stop sending updates when access is revoked.

## Usage

The `Identify` hook turns the HTTP request into the AuthZEN subject and
context, usually from the claims your authentication layer stored in the
request extensions. FerrisKey's `AgentContext` requires `agent`, `delegated`
and `time` (`weekday`, `hour`, `iso`); FerrisKey does not fill them in, so take
`time` from your clock, numbered the way your policies expect.

Any `DecisionPoint` from `zengate-axum` works: a remote PDP through
`zengate_client::Client`, or an in-process `Pdp` through `Local`.

```rust,no_run
use axum::Router;
use axum::routing::post;
use http::request::Parts;
use serde_json::json;
use zengate_client::{BearerToken, Client, ReqwestTransport};
use zengate_mcp::types::{Context, PdpIdentifier, Subject};
use zengate_mcp::{Binding, Caller, McpGuardLayer};

#[derive(Clone)]
struct Agent {
    client_id: String,
    on_behalf_of: Option<String>,
}

fn caller(request: &Parts) -> Option<Caller> {
    let agent = request.extensions.get::<Agent>()?;
    let mut context = Context::new();
    context.insert("agent".to_owned(), json!(agent.client_id));
    context.insert("delegated".to_owned(), json!(agent.on_behalf_of.is_some()));
    context.insert("time".to_owned(), now());
    let subject = match &agent.on_behalf_of {
        Some(user) => Subject::new("user", user),
        None => Subject::new("agent", &agent.client_id),
    };
    Some(Caller::new(subject).with_context(context))
}

# fn now() -> serde_json::Value {
#     json!({ "weekday": 1, "hour": 10, "iso": "2026-12-21T10:00:00Z" })
# }
# async fn mcp_handler(body: String) -> String { body }
# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let identifier = PdpIdentifier::parse("https://iam.example.com/realms/acme/authzen")?;
let pdp = Client::discover(ReqwestTransport::new()?, identifier)
    .await?
    .with_bearer_token(BearerToken::new(std::env::var("PDP_TOKEN")?));

let app: Router = Router::new()
    .route("/mcp", post(mcp_handler))
    .layer(McpGuardLayer::new(pdp, Binding::new("files")?, caller));
# Ok(())
# }
```

Write the parameter type out when the hook is a closure:
`|request: &Parts| ...`.

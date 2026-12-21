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

These names follow the FerrisKey agent schema (`FerrisKey::Tool`,
`FerrisKey::Resource`, `FerrisKey::Prompt`, actions `call_tool`,
`read_resource`, `get_prompt`), so a FerrisKey realm can be the PDP as is.

`initialize`, `ping`, `logging/setLevel`, the `*/list` methods,
`resources/unsubscribe`, notifications and JSON-RPC responses pass without a
decision. Listings are not filtered yet.

## Fail closed

| Case | Reply |
|---|---|
| PDP denies, PDP fails, no caller identified | JSON-RPC error `-32003` `Forbidden` with the request id |
| any other method | same, without calling the PDP; `allow_method` opts a method in |
| batch with one refused request | every request of the batch is refused |
| refused notification | `202 Accepted`, dropped |
| body is not JSON | `400` with JSON-RPC error `-32700` |
| body over `max_body_bytes` (default 4 MiB) | `413` |

`GET` and `DELETE` (server stream, session end) pass through.

## Usage

The `Identify` hook turns the HTTP request into the AuthZEN subject and
context, usually from the claims your authentication layer stored in the
request extensions. Any `DecisionPoint` from `zengate-axum` works: a remote
PDP through `zengate_client::Client`, or an in-process `Pdp` through `Local`.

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
    let subject = match &agent.on_behalf_of {
        Some(user) => Subject::new("user", user),
        None => Subject::new("agent", &agent.client_id),
    };
    Some(Caller::new(subject).with_context(context))
}

# async fn mcp_handler(body: String) -> String { body }
# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let identifier = PdpIdentifier::parse("https://iam.example.com/realms/acme/authzen")?;
let pdp = Client::discover(ReqwestTransport::new()?, identifier)
    .await?
    .with_bearer_token(BearerToken::new(std::env::var("PDP_TOKEN")?));

let app: Router = Router::new()
    .route("/mcp", post(mcp_handler))
    .layer(McpGuardLayer::new(pdp, Binding::new("files"), caller));
# Ok(())
# }
```

Write the parameter type out when the hook is a closure:
`|request: &Parts| ...`.

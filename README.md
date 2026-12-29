<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
  <img src=".github/assets/banner-light.svg" alt="zengate, OpenID AuthZEN for Rust" width="100%">
</picture>

<br>

zengate is a set of Rust crates for the [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0.html), the standard way for an application to ask "may this subject do this action on this resource?". Use it to ask the question, to answer it, or to put it in front of an axum route or an MCP server.

> [!WARNING]
> **zengate is in early development.** Any 0.0.x release can break the API.

## What you can build

| | Goal | Crate |
|:-:|---|---|
| <img src=".github/assets/decide.svg" width="32" alt=""> | **Answer access requests** with Cedar policies or your own logic | [`zengate-pdp`](crates/zengate-pdp), [`zengate-cedar`](crates/zengate-cedar) |
| <img src=".github/assets/enforce.svg" width="32" alt=""> | **Protect axum routes,** with a remote or in-process decision | [`zengate-axum`](crates/zengate-axum), [`zengate-client`](crates/zengate-client) |
| <img src=".github/assets/agents.svg" width="32" alt=""> | **Control what AI agents call** on an MCP server | [`zengate-mcp`](crates/zengate-mcp) |

## How it works

```mermaid
flowchart LR
    caller[User or AI agent] --> pep[Your app or MCP server<br>zengate-axum<br>zengate-mcp]
    pep <-->|allowed?<br>AuthZEN| pdp[Decision point<br>zengate-pdp]
    pdp --> cedar[Cedar policies<br>zengate-cedar]
```

- **It fails closed.** A deny, an error or an unreachable decision point all refuse the request.
- **Each side works alone.** The client talks to any AuthZEN decision point, such as [FerrisKey](https://github.com/ferriskey/ferriskey), and the server answers any AuthZEN client.
- **Conformance can be checked.** `zengate-conformance` runs black-box tests against any decision point over HTTP.

## Quick start

Start the example decision point, which serves the policies in [`library.cedar`](crates/zengate/examples/library.cedar):

```sh
git clone https://github.com/ferriskey/zengate
cd zengate
cargo run -p zengate --example cedar_pdp --features cedar
```

Ask it a question from another terminal:

```sh
curl -s -X POST http://127.0.0.1:8080/access/v1/evaluation \
  -H 'content-type: application/json' \
  -d '{"subject":{"type":"user","id":"alice@example.com"},
       "action":{"name":"can_read"},
       "resource":{"type":"account","id":"123"}}'
```

```json
{"decision":true}
```

With `bob@example.com` the answer is `{"decision":false}`, still with HTTP 200: a deny is a decision, not an error.

## Use it in your project

```toml
[dependencies]
zengate = { version = "0.0.1", features = ["cedar"] }
cedar-policy = "4.16"
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Serve decisions from Cedar policies ([full example](crates/zengate/examples/cedar_pdp.rs)):

```rust,ignore
let policies: PolicySet = std::fs::read_to_string("policies.cedar")?.parse()?;
let pdp = CedarPdp::new(policies, Entities::empty());
let app = PdpRouter::new(pdp, PdpIdentifier::parse("https://pdp.example.com")?).build();
axum::serve(TcpListener::bind("127.0.0.1:8080").await?, app).await?;
```

Protect a route of an axum app (feature `axum`, [guide](crates/zengate-axum)):

```rust,ignore
let app = Router::new()
    .route("/documents/{id}", get(show))
    .route_layer(PepLayer::new(pdp_client, |request: &RequestView<'_>| {
        Some(EvaluationRequest::new(
            request.extensions().get::<Subject>()?.clone(),
            Action::new("can_read"),
            Resource::new("document", request.param("id")?),
        ))
    }));
```

Guard an MCP server (feature `mcp`, [guide](crates/zengate-mcp)):

```rust,ignore
let app = Router::new()
    .route("/mcp", post(mcp_handler))
    .layer(McpGuardLayer::new(pdp_client, Binding::new("files")?, caller));
```

To answer with your own logic instead of Cedar, implement the `Pdp` trait. The [`zengate-pdp` guide](crates/zengate-pdp) shows how.

> [!IMPORTANT]
> The decision point accepts every caller. Before production, put TLS in front of it, authenticate its callers with a layer (OAuth 2.0 bearer tokens or mTLS), and set its `Limits`.

## Crates

| Crate | What it does |
|---|---|
| [`zengate`](crates/zengate) | Re-exports the crates below behind feature flags |
| [`zengate-types`](crates/zengate-types) | The types of the protocol |
| [`zengate-pdp`](crates/zengate-pdp) | The `Pdp` trait and an axum router for the whole API |
| [`zengate-cedar`](crates/zengate-cedar) | Cedar policies behind the `Pdp` trait |
| [`zengate-client`](crates/zengate-client) | HTTP client: discovery, evaluations and searches |
| [`zengate-axum`](crates/zengate-axum) | Middleware that protects axum routes |
| [`zengate-mcp`](crates/zengate-mcp) | Guard for MCP servers over Streamable HTTP |
| [`zengate-conformance`](crates/zengate-conformance) | The spec's examples as fixtures, and a CLI that tests a decision point |

## Spec coverage

| Section | API | Status |
|---|---|---|
| 6 | Evaluation | Done |
| 7 | Evaluations, with the three semantics | Done |
| 8 | Subject, resource and action search | Client and router done, not available with Cedar |
| 9 | Metadata | Done, `signed_metadata` is not verified |
| 10 | HTTPS JSON binding, `X-Request-ID` | Done |

`zengate-mcp` does not filter the lists of tools, resources and prompts yet. The [spec notes](docs/spec-notes.md) explain the choices made where the text is ambiguous.

## Contributing

zengate needs Rust 1.89 or later. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request, and report vulnerabilities as described in [SECURITY.md](SECURITY.md).

zengate is licensed under [Apache 2.0](LICENSE).

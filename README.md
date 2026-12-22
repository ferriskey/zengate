# zengate

Rust toolkit for the [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0.html)
(Final, 11 January 2026): protocol types, a policy decision point (PDP) kit on
axum, a Cedar adapter, a PEP client, axum enforcement middleware, a
conformance harness and an authorization guard for MCP servers.

## Crates

| Crate | Purpose | Status |
|---|---|---|
| `zengate-types` | Serde types for the information model, evaluation, evaluations, search, metadata | usable |
| `zengate-pdp` | `Pdp` trait and search traits, axum router for the `/access/v1/` API and metadata | usable |
| `zengate-cedar` | `CedarPdp`: Cedar policies behind the `Pdp` trait | usable, evaluation only |
| `zengate-conformance` | Spec examples as fixtures, black-box HTTP harness and CLI for any PDP | usable |
| `zengate-client` | Fail-closed PEP client: discovery, evaluation, evaluations, search with pagination | usable |
| `zengate-axum` | `PepLayer`: fail-closed PEP middleware for axum, remote or in-process PDP | usable |
| `zengate-mcp` | `McpGuardLayer`: authorizes MCP tool calls, resource reads and prompts (Streamable HTTP) | usable, listings not filtered |
| `zengate` | Re-exports the above behind feature flags | usable |

## Spec coverage

| Spec section | API | Status |
|---|---|---|
| 6 | `POST /access/v1/evaluation` | done |
| 7 | `POST /access/v1/evaluations`, defaults, `execute_all`, `deny_on_first_deny`, `permit_on_first_permit` | done |
| 8.4 | `POST /access/v1/search/subject` | router done, no Cedar implementation |
| 8.5 | `POST /access/v1/search/resource` | router done, no Cedar implementation |
| 8.6 | `POST /access/v1/search/action` | router done, no Cedar implementation |
| 9 | `GET /.well-known/authzen-configuration` | done, `signed_metadata` not verified |
| 10 | HTTPS JSON binding, `X-Request-ID` | done |

## Usage

### 1. Run the example PDP

```sh
cargo run -p zengate --example cedar_pdp --features cedar
```

It serves the Cedar policies in
[`crates/zengate/examples/library.cedar`](crates/zengate/examples/library.cedar)
on `http://127.0.0.1:8080`. Change the address with `ZENGATE_ADDR` and the
PDP identifier advertised in the metadata with `ZENGATE_PDP`.

### 2. Call it

Discover the endpoints:

```sh
curl -s http://127.0.0.1:8080/.well-known/authzen-configuration
```

```json
{"policy_decision_point":"https://pdp.example.com","access_evaluation_endpoint":"https://pdp.example.com/access/v1/evaluation","access_evaluations_endpoint":"https://pdp.example.com/access/v1/evaluations"}
```

Ask one question:

```sh
curl -s -X POST http://127.0.0.1:8080/access/v1/evaluation \
  -H 'content-type: application/json' \
  -H 'x-request-id: req-42' \
  -d '{"subject":{"type":"user","id":"alice@example.com"},
       "action":{"name":"can_read"},
       "resource":{"type":"account","id":"123"}}'
```

```json
{"decision":true}
```

The response carries `x-request-id: req-42`. With `bob@example.com` the answer
is `{"decision":false}`, still with HTTP 200: a deny is a decision, not an error.

Ask several questions in one call. Top-level `subject` and `action` are
defaults; an item can override them:

```sh
curl -s -X POST http://127.0.0.1:8080/access/v1/evaluations \
  -H 'content-type: application/json' \
  -d '{"subject":{"type":"user","id":"alice@example.com"},
       "action":{"name":"can_read"},
       "evaluations":[
         {"resource":{"type":"document","id":"boxcarring.md"}},
         {"action":{"name":"can_edit"},"resource":{"type":"document","id":"resource-search.md"}}
       ]}'
```

```json
{"evaluations":[{"decision":true},{"decision":false}]}
```

Add `"options":{"evaluations_semantic":"deny_on_first_deny"}` or
`"permit_on_first_permit"` to stop at the first deny or permit.

A request with a missing field is a `400`:

```text
Failed to deserialize the JSON body into the target type: missing field `resource` at line 1 column 81
```

### 3. Use it in your project

The crates are not on crates.io yet. Depend on the repository:

```toml
[dependencies]
zengate = { git = "https://github.com/ferriskey/zengate", features = ["cedar"] }
cedar-policy = "4.16"
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

With Cedar policies, this is the whole server
(same code as [`examples/cedar_pdp.rs`](crates/zengate/examples/cedar_pdp.rs)):

```rust,ignore
let policies: PolicySet = std::fs::read_to_string("policies.cedar")?.parse()?;
let pdp = CedarPdp::new(policies, Entities::empty());
let app = PdpRouter::new(pdp, PdpIdentifier::parse("https://pdp.example.com")?).build();
axum::serve(TcpListener::bind("127.0.0.1:8080").await?, app).await?;
```

With your own logic instead of Cedar, implement `Pdp`:

```rust,ignore
use std::convert::Infallible;
use zengate::pdp::{Pdp, PdpRouter};
use zengate::types::{Decision, EvaluationRef};

struct OwnerOnly;

impl Pdp for OwnerOnly {
    type Error = Infallible;

    async fn evaluate(&self, request: EvaluationRef<'_>) -> Result<Decision, Infallible> {
        let owner = request
            .resource
            .properties
            .as_ref()
            .and_then(|properties| properties.get("owner"))
            .and_then(|owner| owner.as_str());
        Ok(match owner {
            Some(owner) if owner == request.subject.id => Decision::permit(),
            _ => Decision::deny(),
        })
    }
}
```

To expose the search APIs, also implement `SubjectSearch`, `ResourceSearch` or
`ActionSearch` and call `.subject_search()`, `.resource_search()` or
`.action_search()` on the `PdpRouter`. The metadata then lists them.

To add the PDP to an existing axum app: `app.merge(pdp_router)`.

To protect routes of an axum app with the PDP, add `PepLayer` from
`zengate-axum` (feature `axum`). It maps each request to an evaluation and
refuses it with 403 unless the PDP permits:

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

### 4. Before production

- Terminate TLS in front of the router (section 11.1 of the spec).
- Authenticate the callers (PEPs) with a layer, for example OAuth 2.0 bearer
  tokens or mTLS. The router accepts every caller.
- Tune `Limits` (`max_body_bytes`, `max_evaluations`) with `.limits(..)`.

## Requirements

- Rust 1.89 or later (MSRV, set by `cedar-policy` 4.16).

## License

Apache-2.0. See `LICENSE`. Contributions require a DCO sign-off, see `CONTRIBUTING.md`.

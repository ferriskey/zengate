# zengate

Rust toolkit for the [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0.html)
(Final, 11 January 2026): protocol types, a policy decision point (PDP) kit on
axum, a Cedar adapter, and, later, a PEP client, axum enforcement middleware,
an MCP binding and a conformance suite.

## Crates

| Crate | Purpose | Status |
|---|---|---|
| `zengate-types` | Serde types for the information model, evaluation, evaluations, search, metadata | usable |
| `zengate-pdp` | `Pdp` trait and search traits, axum router for the `/access/v1/` API and metadata | usable |
| `zengate-cedar` | `CedarPdp`: Cedar policies behind the `Pdp` trait | usable, evaluation only |
| `zengate-conformance` | Every JSON example of the spec as a fixture | fixtures only |
| `zengate-client` | PEP client | placeholder |
| `zengate-axum` | PEP middleware for axum applications | placeholder |
| `zengate-mcp` | AuthZEN for Model Context Protocol servers | placeholder |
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

## Example

```rust,no_run
use cedar_policy::{Entities, PolicySet};
use zengate::cedar::CedarPdp;
use zengate::pdp::PdpRouter;
use zengate::types::PdpIdentifier;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let policies: PolicySet = std::fs::read_to_string("policies.cedar")?.parse()?;
    let pdp = CedarPdp::new(policies, Entities::empty());
    let app = PdpRouter::new(pdp, PdpIdentifier::parse("https://pdp.example.com")?).build();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
```

Put TLS and caller authentication in front of the router. See `SECURITY.md`.

## Requirements

- Rust 1.89 or later (MSRV, set by `cedar-policy` 4.16).

## License

Apache-2.0. See `LICENSE`. Contributions require a DCO sign-off, see `CONTRIBUTING.md`.

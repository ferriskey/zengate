# zengate-axum

Policy enforcement point (PEP) middleware for axum, backed by an
[OpenID AuthZEN 1.0](https://openid.net/specs/authorization-api-1_0.html)
policy decision point.

`PepLayer` maps each request to an AuthZEN evaluation, asks the PDP, and only
calls the handler on permit. It fails closed. The request is refused when:

| `Denial` | Cause |
|---|---|
| `Unmapped` | the mapper returned `None` (no subject, missing path parameter, ...) |
| `Denied` | the PDP answered `decision: false` |
| `Failed` | the PDP could not be reached or answered something invalid |

Each of them answers `403 Forbidden` with an empty body, unless you set
`on_denial`. On permit, the `Decision` is inserted into the request extensions,
so handlers can read its `context`.

## Decision points

| Type | Feature | PDP |
|---|---|---|
| `zengate_client::Client<T>` | `client` (default) | remote, over HTTP |
| `Local<P: zengate_pdp::Pdp>` | `pdp` | in process, e.g. `zengate_cedar::CedarPdp` |

Implement `DecisionPoint` for anything else.

## Usage

Authenticate first, then add the PEP with `route_layer`, so that path
parameters and the matched path are known when the mapper runs.

```rust,no_run
use axum::Router;
use axum::routing::get;
use zengate_axum::types::{Action, EvaluationRequest, PdpIdentifier, Resource, Subject};
use zengate_axum::{PepLayer, RequestView};
use zengate_client::{BearerToken, Client, ReqwestTransport};

fn evaluation(request: &RequestView<'_>) -> Option<EvaluationRequest> {
    let subject = request.extensions().get::<Subject>()?.clone();
    let action = match *request.method() {
        axum::http::Method::GET => "can_read",
        axum::http::Method::DELETE => "can_delete",
        _ => return None,
    };
    let resource = Resource::new("document", request.param("id")?);
    Some(EvaluationRequest::new(subject, Action::new(action), resource))
}

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let identifier = PdpIdentifier::parse("https://iam.example.com/realms/acme/authzen")?;
let pdp = Client::discover(ReqwestTransport::new()?, identifier)
    .await?
    .with_bearer_token(BearerToken::new(std::env::var("PDP_TOKEN")?));

let app: Router = Router::new()
    .route("/documents/{id}", get(|| async { "document" }).delete(|| async { "deleted" }))
    .route_layer(PepLayer::new(pdp, evaluation));
# Ok(())
# }
```

A closure works as a mapper when its argument type is written out:
`|request: &RequestView<'_>| ...`.

The PDP side, serving the AuthZEN API over axum, lives in `zengate-pdp`.

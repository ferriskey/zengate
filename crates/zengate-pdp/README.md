# zengate-pdp

Build an OpenID AuthZEN Authorization API 1.0 policy decision point on axum.

1. Implement `Pdp` (and optionally `SubjectSearch`, `ResourceSearch`, `ActionSearch`).
2. Build the router with `PdpRouter::new(pdp, identifier)`.
3. Serve it with `axum::serve`, behind TLS and caller authentication.

The router serves:

| Method | Path | Enabled |
|---|---|---|
| `POST` | `/access/v1/evaluation` | always |
| `POST` | `/access/v1/evaluations` | always |
| `POST` | `/access/v1/search/subject` | `.subject_search()` |
| `POST` | `/access/v1/search/resource` | `.resource_search()` |
| `POST` | `/access/v1/search/action` | `.action_search()` |
| `GET` | `/.well-known/authzen-configuration` | always |

When the identifier has a path (`https://pdp.example.com/tenant1`), the API paths
are prefixed with it and the metadata is served at
`/.well-known/authzen-configuration/tenant1`, as section 9.2 of the spec requires.

Fail-closed behaviour:

- A malformed body, a missing required field or an unknown
  `evaluations_semantic` value is a `400`.
- A `Pdp` error is a `400` when `PdpError::kind` says `BadRequest`, otherwise
  a `500` with the body `internal error`. The error itself is logged with
  `tracing`, never sent to the caller.
- Inside `/access/v1/evaluations`, a failing item becomes
  `{"decision": false, "context": {"error": {"status": .., "message": ..}}}` and
  counts as a deny for `deny_on_first_deny`.
- Bodies over `Limits::max_body_bytes` (default 256 KiB) are a `413`. Batches over
  `Limits::max_evaluations` (default 100) are a `400`.
- `X-Request-ID` is copied from the request to the response.

The router does not authenticate callers. Add an authentication layer
(mTLS, OAuth 2.0 bearer tokens) in front of it: section 11.2 of the spec says
the PDP should authenticate the PEP.

```rust
use std::convert::Infallible;

use zengate_pdp::{Pdp, PdpRouter};
use zengate_pdp::types::{Decision, EvaluationRef, PdpIdentifier};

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

let identifier = PdpIdentifier::parse("https://pdp.example.com")?;
let app: axum::Router = PdpRouter::new(OwnerOnly, identifier).build();
# Ok::<(), Box<dyn std::error::Error>>(())
```

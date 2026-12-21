# zengate-types

Serde types for the [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0.html)
(Final, January 2026).

- Information model: `Subject`, `Resource`, `Action`, `Context`, `Decision`.
- Access Evaluation: `EvaluationRequest`.
- Access Evaluations: `EvaluationsRequest` with top-level defaults and
  `evaluations_semantic`, resolved into borrowed `EvaluationRef` values.
- Search: subject, resource and action search requests, `SearchResponse`, pagination.
- Metadata: `PdpMetadata`, `PdpIdentifier`, the well-known path, default endpoint paths.

Fail-closed choices:

- `Decision::default()` is a deny.
- An unknown `evaluations_semantic` value fails to deserialize.
- An evaluation item with no `subject`, `action` or `resource`, and no
  top-level default for it, fails to resolve.
- `PdpMetadata::validate` rejects metadata whose `policy_decision_point`
  differs from the identifier used for discovery, and any non-https endpoint.

```rust
use zengate_types::{EvaluationsRequest, ResolvedEvaluations};

let request: EvaluationsRequest = serde_json::from_str(r#"{
    "subject": { "type": "user", "id": "alice@example.com" },
    "action": { "name": "can_read" },
    "evaluations": [
        { "resource": { "type": "document", "id": "1" } },
        { "resource": { "type": "document", "id": "2" } }
    ]
}"#)?;

let ResolvedEvaluations::Batch(items) = request.resolve()? else {
    unreachable!()
};
assert_eq!(items[1].resource.id, "2");
assert_eq!(items[1].subject.id, "alice@example.com");
# Ok::<(), Box<dyn std::error::Error>>(())
```

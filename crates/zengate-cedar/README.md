# zengate-cedar

[Cedar](https://www.cedarpolicy.com) adapter for `zengate-pdp`. `CedarPdp`
implements `zengate_pdp::Pdp`, so it plugs into `PdpRouter`.

Mapping from AuthZEN to Cedar:

| AuthZEN | Cedar |
|---|---|
| `subject.type` + `subject.id` | principal `type::"id"` |
| `action.name` | action `Action::"name"` |
| `resource.type` + `resource.id` | resource `type::"id"` |
| `context` | request context (validated against the schema when one is set) |

With `with_namespace("App")`, types become `App::type` and actions `App::Action::"name"`.

Fail-closed behaviour:

- If any policy fails to evaluate, the answer is a deny. Plain Cedar skips
  erroring policies, which can turn a failing `forbid` into an allow; this
  adapter does not.
- An AuthZEN type that is not a valid Cedar type name, a context Cedar cannot
  read, or a request that does not match the schema is a `400`
  (`ErrorKind::BadRequest`), and a deny inside a batch.

Not done yet:

- `subject.properties`, `resource.properties` and `action.properties` are
  ignored. Attributes come only from the `Entities` given to `CedarPdp::new`.
- No search API. Cedar has no native search.
- No policy reload. Build a new `CedarPdp` to change policies.

```rust
use cedar_policy::{Entities, PolicySet};
use zengate_cedar::CedarPdp;
use zengate_pdp::PdpRouter;
use zengate_pdp::types::PdpIdentifier;

let policies: PolicySet = r#"
    permit(
        principal == user::"alice@example.com",
        action == Action::"can_read",
        resource == account::"123"
    );
"#.parse()?;
let pdp = CedarPdp::new(policies, Entities::empty());
let app: axum::Router = PdpRouter::new(pdp, PdpIdentifier::parse("https://pdp.example.com")?).build();
# Ok::<(), Box<dyn std::error::Error>>(())
```

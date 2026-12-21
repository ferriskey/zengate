# zengate-client

Fail-closed client for OpenID AuthZEN Authorization API 1.0 policy decision points.

1. Discover the PDP from its identifier with `Client::discover`. The metadata is
   rejected when its `policy_decision_point` differs from the identifier, or when
   an endpoint is not https.
2. Add a bearer token with `with_bearer_token`. `BearerToken` never prints its
   value and is zeroed on drop.
3. Ask with `evaluate`, `evaluations`, `search_*`, or follow every page with `all_*`.

Fail-closed behaviour:

- `is_permitted` returns `false` on any error: transport failure, timeout,
  non-200 status, non-JSON body, body over `Limits::max_response_bytes`.
- `ReqwestTransport` refuses plain http and does not follow redirects. Default
  timeout: 5 seconds. `ReqwestTransport::with_builder` takes your own
  `reqwest::ClientBuilder` (custom TLS roots, proxy) and applies these three
  rules on top of it.
- `evaluations` rejects a response whose number of decisions does not match the
  request and its `evaluations_semantic`. A `deny_on_first_deny` answer that
  stops early must end on a deny.
- `all_*` stops with an error when the PDP sends back a token it already received, or
  after `Limits::max_search_pages` pages or `Limits::max_search_results` results.
- An endpoint missing from the metadata is `ClientError::Unsupported`; no request
  is sent.

```rust,no_run
use zengate_client::{BearerToken, Client, ReqwestTransport};
use zengate_client::types::{Action, EvaluationRequest, PdpIdentifier, Resource, Subject};

async fn can_read(token: String) -> Result<bool, Box<dyn std::error::Error>> {
    let identifier = PdpIdentifier::parse("https://iam.example.com/realms/acme/authzen")?;
    let client = Client::discover(ReqwestTransport::new()?, identifier)
        .await?
        .with_bearer_token(BearerToken::new(token));

    let request = EvaluationRequest::new(
        Subject::new("user", "alice@example.com"),
        Action::new("can_read"),
        Resource::new("account", "123"),
    );
    Ok(client.is_permitted(&request).await)
}
```

Not done yet: `X-Request-ID` generation, token refresh, `signed_metadata`
verification.

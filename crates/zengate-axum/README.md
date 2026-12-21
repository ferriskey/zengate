# zengate-axum

Status: placeholder, no code yet.

Planned: PEP middleware for axum applications. It maps an incoming request to an
AuthZEN evaluation, calls a PDP, and answers 403 on deny or on any PDP error.

The PDP side (serving the AuthZEN API over axum) lives in `zengate-pdp`.

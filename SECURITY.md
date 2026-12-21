# Security policy

## Supported versions

zengate is pre-1.0. Only the latest published minor version gets security fixes.

## Reporting a vulnerability

Report privately through GitHub:
<https://github.com/ferriskey/zengate/security/advisories/new>

Do not open a public issue for a vulnerability.

Include:

1. The affected crate and version.
2. A minimal reproduction (request body, policy, configuration).
3. The impact you observed: for example, an allow where a deny was expected.

A maintainer acknowledges the report within 5 working days and agrees on a
disclosure date with the reporter.

## Scope

In scope: any path where zengate returns an allow it should not, leaks
internal error details or policy data to a caller, or accepts input the
AuthZEN 1.0 specification says must be rejected.

Out of scope: caller authentication and TLS termination. zengate-pdp does not
authenticate PEPs; the integrator adds that layer (section 11.2 of the spec).

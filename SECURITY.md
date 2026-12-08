# Security Policy

## Supported Versions

Security fixes are released for the latest `0.1.x` version of `ccitt`.

## Reporting a Vulnerability

Please report suspected security vulnerabilities privately through
[GitHub Private Vulnerability Reporting](https://github.com/sheaf-pdf/ccitt/security/advisories/new)
rather than opening a public issue.

## Scope

`ccitt` is `#![forbid(unsafe_code)]` and is built to decode and encode untrusted
input under explicit resource bounds. Security-relevant issues include:

- Panics, arithmetic overflows, or out-of-bounds indexing on crafted inputs.
- Allocations or output growth that bypass configured `Limits` (`Limits::output`
  or `Limits::working`).
- Infinite loops or disproportionate CPU amplification on small inputs.

When reporting an issue, please include the triggering input bytes (or a minimal
reproducer) along with the `Params` and `Options` used.

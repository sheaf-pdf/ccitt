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
- Allocations or output growth in a decode that bypass the `Limits` it is given
  (`Limits::output` or `Limits::working`), or rows past a count `Params::rows`
  states.
- Infinite loops, or CPU or memory amplification on small inputs that `Limits`
  doesn't bound.
- Coded output longer than `max_encoded_len` says, which a caller sizes or
  refuses buffers by.

Known, and the caller's to bound (the README's "Untrusted Input" says how): with
`Options::damaged_rows` above 0, damaged-row recovery skips to the next EOL
wherever it is in the bytes given, so a row can be read from bytes after the
block where those are passed too; under `Reading::Pdfium` no fault ends a
decode, so `End::Rows`, and `decode`'s `Ok`, say less than under
`Reading::Strict`; the encoder takes no `Limits`, and its memory grows with the
densest row to 8 bytes a change of color, up to 64 times a row's packed bytes;
and a `Vec` sink holds every fault it's given, which grows with the input. A way
past a limit, or a cost of the same kind that the README doesn't name, is in
scope.

When reporting an issue, please include the triggering input bytes (or a minimal
reproducer) along with the `Params` and `Options` used.

# tls: status

2026-11-30. Where skein's code lags or departs from [tls.md](tls.md).

Unlisted sections have no known gap. Section 4's App public-half reader
shares signing's key parser and refuses without signing; keys refused
only at signing retain the public half the section specifies.

- **Not yet:** 5: the fuzz target.
- **Not yet:** 5: the certificates are still loose in `skein/tests/tls/fixtures`, read by path, not `skein-tls-fixtures`' bytes. [in flight: change 25103]

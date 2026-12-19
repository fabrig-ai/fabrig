# Unbuilt: OAuth

Asked for and not built, one line each, naming the design it came from (`DESIGN.md`).

- The client's JSON reader types, `Json` and `Collector` in `skein-oauth`, omitting the token bytes they hold from `Debug`, as every other type carrying a token does. From the oauth README and its status file.
- Reading a refresh's ID-token profile claims when the token carries no `nonce` claim: the profile checks were asked to be independent of the nonce, which a refresh has none to compare with, and the reader still requires the claim, so such a refresh reads no claims. From the oauth README and its status file.
- The client's sign-in start taking its visit URL from the sign-in's own state rather than from a pair of `Option`s and an `expect` in its key fetch, as the `debt-26` request's leftovers ask. From the oauth README's status file.
- One state enum per lifecycle in the accounts driver's exchange, whose `pending_grant`, `aborted` and `file_active` sit beside its stage, and one handler per state and event in both the client's and the driver's machines, as skein's programming model asks. From the accounts status file and the oauth README.
- The accounts world's scenarios as data: fixture, private-file fault, owner-script and expectation rows in place of its branches on a story's name, and a step script each tier interprets for the paste-and-listener ordering, restart, listener-close and browser-stage paths, or an agreed departure from skein's testing strategy. From the accounts status file, the oauth README and the debt item `D048-oauth-accounts-world-copies.md`.
- Carrying an over-long redirect's length and bound, which the driver reports at the sign-in's failure, through an owner's domain and client wire to its sign-in page. From the oauth README and its status file.

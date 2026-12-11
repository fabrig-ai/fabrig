# renewed-sign-ins: status

2026-12-11. Where the design lags or departs from [renewed-sign-ins.md](renewed-sign-ins.md).

- **Design lags:**
  - 2: temper's `protocol/configuration/limits.md`, section 1, keeps the sign-in's lifetime a day and among the stock-covers-dev test's exceptions.
  - 3: `../domain/people/README.md`, section 3: a sign-in lives its lifetime from its making, with no step, and expires at its original monotonic lifetime or its saved wall expiry; nothing renews it, and people has no `Renew`; the full answer's earliest expiry is the moment by which one will have ended.
  - 4: `../protocol/client/sign-in.md`, section 1, and `../protocol/store/secrets.md`, sections 3 and 4: the component checks a credential's saved expiry and asks nothing of people; a sign-in's digest is kept once, at its making; the restart sweep erases orphaned digests and reconciles no expiry.
  - 5: `../protocol/client/default-http.md`, section 3, and `../protocol/client/wire.md`, 2.2: the cookie's `Max-Age` is the sign-in's remaining life, from `Minted`'s expiry.
  - 6, 7: temper's `protocol/setup/box-connect.md`, sections 2 and 3: reuse is "unchanged, including expiry", "Never renew on a normal call", and the print gives the expiry as a date to rerun setup by.
- **Design departs:** none.
- **Open:** 10: a ceiling for a sign-in in use, an asked link's cap under renewal, `people.sign_ins`, and dev.fabrig.ai's override, each with its recommendation.

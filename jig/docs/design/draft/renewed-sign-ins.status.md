# renewed-sign-ins: status

2026-12-11. Where the design lags or departs from [renewed-sign-ins.md](renewed-sign-ins.md).

- **Design lags:**
  - 2: temper's `protocol/configuration/limits.md`, section 1, keeps the sign-in's lifetime a day and among the stock-covers-dev test's exceptions.
  - 3: `../domain/people/README.md`, section 3: a sign-in lives its lifetime from its making, with no step, and expires at its original monotonic lifetime or its saved wall expiry; nothing renews it, and people has no `Renew`; the full answer's earliest expiry is the moment by which one will have ended.
  - 3: `../domain/engine/peers.md`, section 1: the parties' port admits no renewal as new work.
  - 3: `../protocol/client/sign-in.md`, section 3: the printed link's full names the earliest expiry as when room comes; section 4: an asked link's cap means a credential can't outlive itself through a link, where the draft has the cap bound the sign-in's initial expiry and no renewal.
  - 4: `../protocol/client/sign-in.md`, sections 1 and 7: the component checks a credential's saved expiry and asks nothing of people, and a credential past it is answered signed out at once; `../protocol/store/secrets.md`, section 3: a sign-in's digest is kept once, at its making; the component's limits carry neither the lifetime nor `people.sign_ins`.
  - 4: `../client/domain/contract/documents.md`, section 1: `me`'s `sign_in_expires` is the moment by which the sign-in ends unless signed out sooner, where a use may now renew past it.
  - 5: `../protocol/client/default-http.md`, section 3, and `../protocol/client/wire.md`, 2.2: the cookie's `Max-Age` is the sign-in's remaining life, from `Minted`'s expiry.
  - 6, 7: temper's `protocol/setup/box-connect.md`, sections 2 and 3: "Never renew on a normal call", and the print gives the expiry as a date to rerun setup by.
- **Design departs:** none.
- **Open:** none.

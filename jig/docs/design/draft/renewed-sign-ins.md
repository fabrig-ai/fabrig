# Sign-ins renewed by use

Draft, 2026-12-11, from the user that day: sign-ins "last at least 14
days, and [are] renewed automatically for another 14 days every time
they are used, or perhaps once a day", so that "people just don't
suddenly experience expired sign-ins after they have been using them
regularly and also after they paused using it for a little way, say up
to 2 weeks". It covers every way of signing in. temper's
`draft/config.md`, 5.2, which kept the lifetime a day, now cites it.

Today every sign-in expires a fixed `people.sign_in_lifetime_ms` after it
was made, whatever its use (`../domain/people/README.md`, section 3).
That holds however it was made: Google's `Mint`, the printed link, an
asked link, a browser's approval, `temper box connect`, a service. The
stock sets one day, so a Box's sign-ins end a day after they start.
fabrig's own deployment overrides it to seven days. Nothing renews a
sign-in: a person signs in again.

## 1. In one page

- **A sign-in lives at least 14 days past its last use.** The stock's
  `people.sign_in_lifetime_ms` becomes 14 days (section 2). A sign-in's
  life is that lifetime plus a *step* of one day, from its making or its
  last renewal, and a use renews it once its life left falls below the
  lifetime. So it is written about once a day while in use, and after
  any use it has between 14 and 15 days left (section 3).
- **One rule for every sign-in.** Renewal is jig's, in people and the
  clients' component, so each way of signing in, jig's own and the
  application's `Mint`, renews the same way, with nothing for an
  application to do.
- **People renews; the component asks.** The clients' component already
  reads each credential's saved expiry from the secrets' store when it
  admits an exchange. When that expiry is due, it asks people to renew
  the sign-in, beside handling the exchange, never holding it. People
  saves the new expiry and arms both clocks again. The component then
  keeps the digest with it (section 4).
- **A browser's cookie outlives the sign-in.** Its `Max-Age` becomes the
  longest a browser keeps, 400 days, and the engine alone decides
  whether the sign-in is live. So a renewal sets no cookie (section 5).
- **The credential never changes.** A terminal, an agent's bound
  directory and a service keep the credential they hold. No client signs
  in again, and no client changes for renewal itself (section 6).
- **Words follow.** temper's `box connect` and its help say that use
  keeps a sign-in alive, not that rerunning setup renews one (section 7).
- **No format changes.** People's `SignIn` record, the secrets' `Digest`
  row and every wire keep their layouts. A renewal writes new values into
  the two rows.

## 2. The lifetime

- **14 days in the stock:** `jig-protocol-config`'s stock sets the
  sign-in's lifetime to 14 days, for every application on jig's stock,
  temper among them. `small`'s figure, a test's, stays as it is.
- **temper's limits:** `temper/docs/design/protocol/configuration/limits.md`,
  section 1, says the lifetime is 14 days, renewed by use, in place of
  "The sign-in's lifetime stays a day". The stock-covers-dev test and
  the section's list of its exceptions drop the lifetime, since 14 days
  covers dev's seven.
- **A deployment's override stands.** A deployment that overrides
  `people.sign_in_lifetime_ms` keeps its figure, now renewed by use, so
  dev.fabrig.ai's sign-ins live seven days past their last use until its
  operator drops the override (section 10). This draft promises 14 days
  for the stock, not for an override.
- **The limit's line:** `jig-protocol-config`'s names row for
  `people.sign_in_lifetime_ms` says "Bounds how long a sign-in lives past
  its last use." The help's generated limits page follows from it
  (`temper/docs/design/protocol/documentation.md`, section 8).
- **Sign-ins live at the upgrade** keep their saved expiry. Their first
  admitted exchange before it is due, so it renews them to the new life.
  One left unused past its old expiry expires as it would have.

## 3. Renewal, in people

- **The step** is one day, or half the lifetime where that is shorter, so
  that a test's minute-long lifetime renews too. People derives it from
  the lifetime.
- **A sign-in's life:** a sign-in made gets a saved expiry of people's
  wall time plus the lifetime and the step, and a monotonic deadline that
  far from now. That is one step longer than today. An asked link's cap
  still bounds it, as today.
- **Asked by the component, decided by people:** a new event for people,
  `Renew { reply_to, sign_in }`, beside `Whose`
  (`../domain/people/README.md`, section 3), admitted as new work as a
  sign-out is (`../domain/engine/peers.md`, section 1).
- **A live sign-in is renewed:** one known, not ended, and live by both
  clocks gets a saved expiry of people's wall time plus the lifetime and
  the step. Its monotonic deadline becomes the lifetime plus the step
  from now, armed from now, not derived from the wall expiry. People
  saves its `SignIn` record with the new expiry, re-arms its timer, and
  moves it in its expiries' index. It answers `Renewed { expires }`. A
  renewal always sets both from now, even where a wall correction makes
  the new wall expiry earlier than the saved one, so the two clocks
  agree again.
- **Any other is signed out:** one unknown, ended or past either clock is
  answered `SignedOut`, and nothing is written. A sign-in past either
  clock is ended there, as its timer would end it (its end said, its
  digest erased).
- **An expiry past the clock's range** leaves the sign-in unrenewed,
  answered as making one is refused for arithmetic.
- **Both clocks, from the last renewal:** a sign-in expires when either
  its monotonic deadline from its making or last renewal, or its saved
  wall expiry, is reached. This replaces "its original monotonic
  lifetime" in section 3's text. A backward wall correction still never
  extends the monotonic deadline.
- **Every sign-in alike:** a person's, a service's and an asked link's.
  An asked link's cap bounds the sign-in it makes. A renewal treats that
  sign-in as any other (section 10).
- **Capacity is untouched:** a renewal makes no sign-in, so it is never
  answered full and counts nothing. The full answer's earliest expiry is
  the earliest saved expiry *now*. A sign-in still in use renews past it,
  so it promises no room, and the section's words ("by which one will
  have ended") say so.
- **Restart:** a renewal is a commit like any other. A restart restores
  the renewed expiry, and the start's timer translation is unchanged.

## 4. Renewal, in the clients' component

- **Which exchanges renew:** one that carries a sign-in's credential,
  whose credential is accepted, and whose message passes the component's
  decoding and admission. That is a keyed request (a replayed one
  among them), a read, a watch's opening or closing, a batch (once), an
  application's request, a link's or an approval's ask, an approval's
  reading or deciding, and an OpenID `Authorize` from the person's
  browser (`../protocol/client/openid.md`). Malformed, refused or
  over-limit traffic renews nothing.
- **What renews nothing:**
  - a sign-in's own messages (a link's, a service's, an approval's
    take), which make or keep a sign-in. The printed link's *Reuse
    extends nothing* stays (`../protocol/client/sign-in.md`, section 3);
  - a sign-out, which ends the sign-in;
  - a stream's opening, what it streams, and its end. A stream is opened
    by a client that makes exchanges, and a page left open with no
    exchange for a lifetime is a pause past it;
  - a public read, and the OpenID provider's `Redeem` and `Claims`, which
    carry no person's credential.
- **When it is due:** when the saved expiry the component read is earlier
  than its wall time plus the lifetime. The component's limits gain the
  people's lifetime, given by the protocol layer from the same
  configuration, as it gives `link_span` today. The component needs no
  step: people's life of the lifetime plus the step makes it due a step
  after each renewal.
- **Asked beside the exchange:** the component sends people `Renew` and
  handles the exchange as checked, at once, with the expiry it read. The
  renewal is the sign-in's, not the exchange's. It runs to its end even
  if the exchange's connection ends.
  - `Renewed { expires }`: once people's commit of it is durable, the
    component keeps the sign-in's digest with the new expiry. That is the
    secrets' store's `Keep` under the sign-in's number, replacing the
    row with its digest unchanged (`../protocol/store/secrets.md`,
    section 3). The next exchange reads the new expiry;
  - `SignedOut`: nothing is kept. The sign-in's ending reaches the
    component as any ending does;
  - not ready or busy: nothing is kept, and a later exchange asks again.
- **Bounded:** at most one renewal per sign-in is in flight, and at most
  the component's exchanges in all. An exchange due while its sign-in's
  renewal is in flight, or while the bound is full, asks none.
- **An ending wins.** People answers no `Renewed` after a sign-in's end,
  and the core's events reach the component in order. When the component
  hears an ending, it drops a `Renewed` whose keep it hasn't sent. It
  sends the erase only after a renewal keep already sent is answered, so
  the erase is the last write for that sign-in
  (`../protocol/store/secrets.md`, section 4).
- **The secrets' expiry never passes people's:** the component keeps the
  new expiry only after people's commit, as a sign-in's digest is kept
  only after it is committed (`../protocol/store/secrets.md`, section 3).
  A crash between the two leaves the secrets' expiry earlier than
  people's. The component would then reject the credential at that
  earlier expiry, so the restart repairs it.
- **Reconciled at start:** the restart sweep already erases each digest
  whose sign-in people did not hand up (`../protocol/store/secrets.md`,
  section 4). It also keeps each remaining digest with its sign-in's
  saved expiry where the two differ. For that, people hands up each
  sign-in's expiry beside its number. The sweep makes no digest and
  revives no ended sign-in.
- **`me`'s expiry:** a read of `me` carries the expiry its exchange was
  checked with, so `temper ctl me` shows the renewed one a use after the
  renewal. A named watch carries its stream's, as it does today
  (`../client/domain/contract/documents.md`). Nothing is pushed for a
  renewal.

## 5. The browser's cookie

- **It outlives the sign-in:** the default mapping's cookie
  (`../protocol/client/default-http.md`, section 3) is set at a sign-in
  with `Max-Age` 400 days, the most a browser keeps (RFC 6265bis caps
  `Max-Age` there), in place of the sign-in's remaining life. Signing out
  clears it with `Max-Age=0`, as today. The engine decides whether the
  sign-in it carries is live: a cookie whose sign-in expired is answered
  signed out, as one ended is, and the browser shows its sign-in page.
- **Why not set it again at each renewal:** a renewal's cookie would ride
  on one exchange's reply. A lost reply leaves the old `Max-Age` in the
  browser, which then drops the cookie while the sign-in is live. A late
  reply can set an old credential over a newer sign-in's cookie. A
  batch's head goes out at its first part, before a renewal could answer.
  A cookie that outlives the sign-in has none of these problems, and
  needs no wire change.
- **An application's own cookie setting** follows: the function the
  application's server uses after `Minted` sets the same long `Max-Age`.
  `Minted` still carries the sign-in's expiry, its wall time, for an
  application that shows it (`../protocol/client/wire.md`, 2.2).
- **Browsers signed in before the upgrade** hold cookies whose `Max-Age`
  was their sign-in's remaining life, a day at most on a Box. Each such
  browser signs in once more after the upgrade, and its new cookie is the
  long one.
- **A browser used past 400 days** without signing in again loses its
  cookie then, and signs in once. That is the only ceiling a sign-in in
  use meets (section 10).

## 6. Terminals, agents and services

- **Nothing to do:** `temper ctl`, the TUI, a box-bound directory and a
  service's client keep the credential they hold. Each of their
  exchanges that reaches the engine renews it there, and their next `me`
  read shows the new expiry. `pending`, which stays offline, renews
  nothing.
- **A service** still signs in again when its sign-in ends, as today. A
  service in use now rarely does.
- **box connect's reuse**
  (`temper/docs/design/protocol/setup/box-connect.md`, section 3) keeps
  the saved bearer as today: one that `me` verifies is reused, and only a
  definite signed-out answer, or no bearer, signs in afresh. Its words
  change in two places. "Reuse unchanged, including expiry" becomes
  "reuse the same sign-in", because the verifying `me` may itself renew
  it. "Never renew on a normal call" becomes "never sign in afresh on a
  normal call". Its tests check reuse by the same sign-in's number and
  the party, never by an unchanged expiry.

## 7. What people read

- **`temper box connect`'s print**
  (`temper/docs/design/protocol/setup/box-connect.md`, section 2): its
  `Expires:` line becomes `Expires: <UTC> if unused; each use renews it`.
  The date then reads as a deadline for idleness, not a date to come
  back (`temper/crates/temper-client-shell-cli/src/connect.rs`).
- **Its help:** the command's notes
  (`temper/crates/temper-client-shell/src/box_connect.rs`, which makes
  `help/reference/commands.md` and the shell's `reference/temper-args.md`)
  say "Rerun to refresh the skill, or to sign in again after the sign-in
  was signed out or went unused past its lifetime". That replaces
  "renew an expired or signed-out sign-in". The pages are made again
  from it (`temper/docs/design/protocol/documentation.md`, section 8).
- **ctl's help** (`help/ctl.md`, *Box-bound DIR*) says "Each call that
  reaches the Box keeps it signed in. If it ends, signed out or unused
  past its lifetime, stop and ask the person to rerun setup; ctl never
  signs in again by itself". That replaces "ctl calls never renew it".
- **The Box's help** (`help/box.md`): "Rerun setup after sign-out or
  expiry" stays. "Slots full? Wait for the reported expiry" becomes
  "Slots full? The reported time is the earliest a sign-in now expires;
  one still in use renews past it, so sign out a client you no longer
  use".
- **`temper ctl me`** keeps `sign-in expires: U`, the current expiry.

## 8. What doesn't change

- The lives of ways in, which are not sign-ins: the printed link's and an
  asked link's `link_span`, an approval's 10 minutes, and Google's
  sign-in cookie (`sign_in.deadline_ms`, the flow's life alone).
- Forgejo's own session, which temper's OpenID provider doesn't hold
  (temper's `protocol/openid-provider.md`).
- Signing out, an owner's reissue or removal of a service, and every
  ending: each still ends a sign-in at once.
- `people.sign_ins`, 32 in the stock, and the full answer's shape
  (section 10).
- The wires: `SignedIn`'s `expires`, `Minted`'s and `me`'s
  `sign_in_expires` keep their layouts and mean the sign-in's expiry
  now.
- People's and the secrets' stored layouts.

## 9. Parts and checks

Each part lands with its focused tests: people's in `jig-domain-people`
and `jig/tests/people`, the component's in `jig-protocol-engine-clients`,
the cookie's in `jig-protocol-engine-clients-http`. The joined ones are
in `jig/tests/core` and `jig/tests/client-protocol`, which runs the
service and the HTTP mapping together.

1. **People's life and `Renew`** (section 3). Check that:
   - a sign-in made expires at wall plus lifetime plus step, by both
     clocks, and an asked link's cap still bounds it;
   - a live sign-in renewed is saved and answered with wall plus
     lifetime plus step, and its monotonic deadline is re-armed from
     now, so the old deadline ends nothing and the new one does;
   - after a backward wall correction, a renewal sets both clocks from
     now;
   - an unknown, ended, or past-either-clock sign-in, each clock at
     equality included, is answered `SignedOut` with nothing written;
   - an overflowing expiry leaves the sign-in as it was;
   - a renewal at a full pool is never full, and the next full answer
     shows the updated earliest expiry;
   - a restart restores the renewed expiry.

   The simulation world (`jig/tests/people`) renews at random among its
   sign-ins.
2. **The component's renewal** (section 4). Check that:
   - an exchange whose read expiry is just under wall plus lifetime asks
     once, and one at or above it asks nothing;
   - the exchange is answered without waiting, and the next exchange
     reads the kept expiry;
   - concurrent due exchanges send one `Renew`, and the bound holds;
   - a sign-in message, a sign-out, a stream's opening, a public read, a
     malformed or refused exchange, and `Redeem` and `Claims` each renew
     nothing;
   - `SignedOut`, not ready and busy keep nothing;
   - an ending before people's answer, during the keep, and after it
     leaves the digest erased, whether the ending is a sign-out, an
     expiry or a service's reissue;
   - the exchange's connection ending mid-renewal still finishes it.
3. **Reconciliation** (section 4). Check that a crash after people's
   commit and before the keep is repaired at the restart. A use after
   the old secrets' expiry and before the new one is then admitted. An
   ended sign-in is neither revived nor given a digest.
4. **The cookie** (section 5). Check that a sign-in's and a `Minted`'s
   cookie carry `Max-Age` 400 days and the exchange's `Secure`, a
   sign-out clears it, and an expired sign-in's cookie is answered signed
   out.
5. **The stock and words** (sections 2, 6 and 7). Check that:
   - the stock test reads 14 days, and the stock-covers-dev test passes
     with no exception for the lifetime;
   - box connect's print test shows the new line, and its reuse tests
     check the sign-in's number rather than its expiry;
   - the generated reference pages show the new figure and lines.
6. **A joined story** (`jig/tests/client-protocol`). Check that:
   - a client used every 13 days for three lifetimes stays signed in;
   - a client used once just before a renewal is due, then left 14 days
     less a minute, is still signed in;
   - a client left unused expires within the lifetime plus the step
     after its last use.

## 10. Open questions

- **No ceiling for a sign-in in use?** A sign-in in use is renewed
  indefinitely, as asked, and a browser's cookie meets 400 days.
  *Recommendation:* no ceiling of jig's. Signing out, an owner's removal
  and a service's reissue end a sign-in at once, and a ceiling would
  bring back the sudden expiry this draft removes. A deployment that
  needs one gets a limit of its own later.
- **An asked link's sign-in renewed past its cap?** Today its cap, the
  asking sign-in's saved expiry, means a credential can't outlive itself
  through a link (`../protocol/client/sign-in.md`, section 4).
  *Recommendation:* the cap bounds the sign-in made, and a renewal treats
  that sign-in as any other. The asking sign-in renews by use too, and
  both are the same party, so a link gives no more than the credential
  that asked for it already has while used. The alternative is to renew
  it only up to the asking sign-in's current expiry. A browser opened
  from `temper ctl link` would then end while its person still uses it,
  whenever the terminal that asked goes unused.
- **`people.sign_ins` at 32?** A sign-in left unused now holds its room
  for up to 15 days rather than a day, but one in use is never replaced
  by a fresh one. *Recommendation:* keep 32. A Box's person holds a
  handful (a browser or two, a TUI, a ctl directory, an agent's bound
  directory). Raise it only if full is seen.
- **dev.fabrig.ai's seven-day override:** *Recommendation:* its operator
  drops it once this lands, so dev takes the stock's 14 days. The
  override is the operator's, never a change's.

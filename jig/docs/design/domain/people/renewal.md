# Renewal

2026-12-11. How a sign-in lives past its last use: people renews it when
the clients' component asks, so that one in use never expires and one
left unused does, a lifetime after its last use. It carries
`../../draft/archive/renewed-sign-ins.md`, sections 2 and 3, and holds for every
way of signing in (`README.md`, section 3), jig's own and the
application's `Mint`, with nothing for an application to do. Which
exchanges ask, and when, is the component's
(`../../protocol/client/sign-in.md`, section 7).

## 1. A sign-in's life

- **The step** is one day, or half the configured lifetime
  (`people.sign_in_lifetime_ms`, `../../protocol/limits.md`) where that
  is shorter, so that a test's minute-long lifetime renews too. People
  derives it from the lifetime; it is no limit of its own.
- **Made:** a sign-in gets a saved wall expiry of people's wall time
  plus the lifetime and the step, and a monotonic deadline that far from
  now. An asked link's cap bounds that initial expiry alone
  (`README.md`, section 3).
- **Renewed by use:** an exchange that uses its credential renews it
  once its life left falls below the lifetime. So it is written about
  once a step while in use, and after any use it has between the
  lifetime and the lifetime plus the step left.
- **Both clocks, from the last renewal:** it expires when either its
  monotonic deadline, from its making or last renewal, or its saved wall
  expiry is reached, as its timer ends it (`README.md`, section 3).
- **A backward wall correction** never extends the monotonic deadline,
  and leaves the saved wall expiry ahead of it by as much. The component
  asks by the wall expiry alone, so it asks that much later. A
  correction under the lifetime still leaves its ask before the
  monotonic deadline, and a sign-in in use lives on; one of a lifetime
  or more, a broken clock, may end a sign-in in use once.
- **A deployment's override** of the lifetime is renewed as the stock's
  is: its sign-ins live its figure past their last use.

## 2. Renew

- **Asked by the component, decided by people:** `Renew { reply_to,
  sign_in }`, beside `Whose` (`README.md`, section 3), is admitted as new
  work as a sign-out is (`../engine/peers.md`, section 1). Before
  people's restoration, and while the core stops, it is answered not
  ready, as `Whose` is.
- **A live sign-in is renewed:** one known, not ended, and live by both
  clocks gets a saved expiry of people's wall time plus the lifetime and
  the step, or keeps its saved expiry where that is later, so that a
  renewal never shortens it. Its monotonic deadline becomes the lifetime
  plus the step from now, armed from now, never derived from the wall
  expiry. People saves its `SignIn` record with the expiry, re-arms its
  timer and moves it in its expiries' index, and answers
  `Renewed { expires }`, released once that commit is durable.
- **An asked link's sign-in** renews as any, past its cap: a link's
  sign-in starts with no later an expiry than its asker's, and both are
  the same party's and renew by use, so a link gives no more than the
  credential that asked for it already has while used.
- **Any other is signed out:** one unknown or ended is answered
  `SignedOut`, and nothing is written. One past either clock, each at
  equality included, is ended there, as its timer would end it: its end
  is said and its digest erased, no renewal is written, and it is
  answered `SignedOut`.
- **An expiry past the wall clock's range** leaves the sign-in as it
  was, refused for arithmetic as making one is.
- **Capacity is untouched:** a renewal makes no sign-in, so it is never
  answered full and counts nothing. The full answer's earliest expiry is
  the earliest saved expiry now, and a sign-in still in use renews past
  it, so it promises no room (`README.md`, section 3).
- **Restart:** a renewal is a commit like any other. A restart restores
  the renewed expiry, and the start's timer translation is unchanged.
- **At an upgrade,** sign-ins saved before it keep their saved expiry,
  and renew at their first due use while still live; one left unused
  past it expires as it would have.
- **No format changes:** the `SignIn` record keeps its layout, and a
  renewal writes a new value into it. `SignedIn`'s `expires`, `Minted`'s
  and `me`'s `sign_in_expires` keep theirs and mean the sign-in's expiry
  now.

## 3. Why

- **A step:** the user asked (2026-12-11) that sign-ins be renewed by
  use, "or perhaps once a day". A life of the lifetime plus a step
  leaves every use at least the lifetime, at one write a step.
- **People decides:** it owns sign-ins and both their clocks; the
  component already reads each credential's saved expiry, so it asks.
- **Never shortened:** so the secrets' expiry, written after people's
  commit, never passes it (`../../protocol/store/secrets.md`, section 3).
- **Weighed and not taken:** people checking every exchange, a round
  trip to the core on each request; a due test by both clocks, a new
  protocol for a broken clock; a ceiling of jig's on a sign-in in use,
  which would bring back the sudden expiry renewal removes. The draft's
  notes give the rest (`../../draft/archive/renewed-sign-ins.notes.md`).

## 4. Later

None.

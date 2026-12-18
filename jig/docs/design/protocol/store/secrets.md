Contract: how jig's store keeps secrets, the secrets' store's directory, keys and rows, who writes them and when they are used, erased and copied; old stores and the previous and next releases of jig read the store, and every component that holds a credential relies on its rules.

# The store: secrets

A second skein-kv store, in each generation's `secrets/`
([`opening.md`](opening.md)), holds every secret jig and the application
keep; the main store, its snapshots, its logs and its transcripts hold
none. `jig-protocol-store` builds it: `secrets.rs` (keys, writes,
adoption, the sweep) and `secrets/codec.rs`, over the family in
`jig/crates/jig-protocol-store-families/schema/secrets-v1.schema`. The
accounts' `Moved` record a carried value may hold is
`jig/crates/jig-protocol-accounts-codec/schema/moved-v1.schema`, and a
source's record skein's OAuth `SavedToken`.

## Its directory

- **Private:** the directory is opened private, `0o700`, its files
  `0o600`, owned by the engine's user. A checked upgrade requires each
  of its files to be a regular file, private to that user, with one
  link.
- **Copied, never linked:** an upgrade, a checkpoint and a restore copy
  its files, each `0o600` with one link, into a private directory
  ([`opening.md`](opening.md), [`checkpoints.md`](checkpoints.md)).
- **Its own commits,** numbered by skein-kv apart from the main store's;
  a generation's manifest names its last.

## Keys and rows

Each key is two tag bytes, then a `u64` number, written with skein-kv's
key writer; each row is a versioned record of the family
`jig-store-secrets`, version 1, outside the layouts' registry and fixed
at its version: a change to it designs, in its own landing, how existing
stores reach it.

| Key | Owner | Number | Row |
|---|---|---|---|
| `[1, 0]` | a minted credential | its sign-in's | `Digest { expiry, digest }` |
| `[1, 1]` | a service's credential | the service's | `Digest`, its expiry `u64::MAX` |
| `[2, 0]` | the application's own records (its connectors' credentials) | below 2^63, the application's | the application's own family, which it decodes itself |
| `[2, 0]` | a value a request carried | from 2^63 up, drawn by jig | `Carried`: a key, an application's value, or a moved account (`Moved`) |
| `[2, 1]` | the carried values' next number | none | `NextCarried { next }` |
| `[3, 0]` | a signed-in source | the source's | `Source`: its OAuth record, or its LLM key |
| `[4, 0]` | the public identifiers' key | 0 | 32 bytes, a row of its own encoded by `secrets/codec.rs` |

- **A row says what it holds,** by its key and its enum's variant, never
  guessed from its bytes. A value that disagrees with its key's owner is
  refused.
- **The application's rows** are under its prefix `[2, 0]`, its keys
  relative to it; jig's owner set names the family's ranges, the
  application's left out.
- **Each bound is its producer's ceiling,** a secret's `N` its value's
  bound; the version, tags and options add bytes, which each row's bound
  and the store's worst case count.
- **Digests are of the value held,** never of its envelope: every digest
  a conditional write states (an adoption's, a keep's replaced record's,
  a key's) is the SHA-256 of the value. A held record's digest is taken
  before it is decoded, so one that does not decode can still be
  replaced.
- **The public identifiers' key** is drawn by the clients' component
  from its random source at its first start and never changes, so a
  public address stays the same across restarts.
- **A program source's login is not here:** it is the program's own, on
  each host.

## Who writes, and when

- **Components alone write,** through the protocol layer's routing. The
  domain names a secret by number, never holds one, and never sees this
  store's commits. Writes commit in the order they are sent.
- **Kept before used:**
  - a sign-in is committed first, which gives it its number; its
    credential's digest is then kept, and durable, before the clients'
    component answers the credential. A crash between leaves a sign-in
    no client holds a credential for, which expires with its time;
  - at a renewal, once people's commit is durable, the sign-in's row is
    kept again, the digest unchanged and the expiry the renewed one, so
    the row's expiry never passes people's;
  - skein's OAuth driver takes this store as its keeper: each new record
    is kept under its source's number, stating the digest of the record
    it replaces, and the driver lends its token only once the keep is
    durable;
  - a carried value is kept before the core sees the request carrying
    it, which names it by its number and digest only. Where the core
    leaves the request unused it says so, and the component erases the
    value it kept.
- **Carried numbers are jig's:** drawn from 2^63 up, never one the
  request names; the next number is its own row, written in the commit
  that keeps the value, so no number is drawn twice, an erased one
  included. A number already holding a value is never written over: the
  carry is refused and nothing is kept.
- **Adopted before granted:** the accounts component checks a carried
  LLM key against its bound, then asks the store to adopt it into the
  source's row, naming the digest it replaces, or none for a new source.
  Adoption writes the source's row and erases the carried row in one
  secrets commit; a missing carried value or a changed digest answers
  stale and changes neither. The key is granted only once adoption is
  durable. A moved account's record is adopted the same way, the row
  holding the record in skein's form; it is added to the driver only
  once adoption is durable, and lent only after its first refresh is
  kept.
- **A moved-out record is read, never copied in the store;** its row is
  erased when the move is written.
- **A pasted address is held, never kept:** carried as a key is, under a
  number from 2^63 + 2^62 up, drawn in memory for this run alone; the
  store writes nothing for it, drops it at its close, and answers
  `Stale` without holding it when its held values are full. A crash
  loses it with the sign-in it was for.

## Lookup and erasure

- **A presented credential names its sign-in:** its number and random
  bytes. The component gets the digest by number, and the clients'
  component compares in constant time.
- **Erased** when the core says a sign-in ended or expired, or a service
  was removed; and when the accounts child says a source was signed out
  or removed, a key replaced, a record revoked, or a move written.
- **Swept at start:** once people's families are restored, each of
  jig's digests whose sign-in or service was not handed up is erased;
  once the accounts child has named every source to restore, the source
  rows neither configured nor named are erased, orphaned keys included.
  Configured sources are spared, and every application row. Every link
  is made before a sweep runs, so a link's refusal erases nothing.
- **Served only once the start's wires are durable,** at every start and
  never before ([`opening.md`](opening.md)).

## Failure

A failed commit of this store stops the engine, as the main store's
does: what it was keeping is never handed out. A row whose envelope
does not decode fails the read and stops the engine. A write that finds
the pending-write table full (`secrets.queued`), or that skein-kv
refuses past its budget, stops the store.

# The forge kit

## Purpose

What skein gives a service that works on a code forge, Forgejo or GitHub: a
neutral vocabulary of calls that each forge's dialect renders, a component that
runs those calls and hears the forge's deliveries, and a client domain that
keeps a bounded view of a forge and makes each write at most once. It serves a
service's protocol layer, which owns the component, and its forge connector,
which owns the client; temper is the first. Making a forge ready is the
[setup](setup/README.md) sub-area's; the fake forges and the conformance are
the testing area's. The kit names no service.

## Ideas

- **Shaped like skein's LLM crates:** `skein-forge` is to forges what
  `skein-llm` is to providers, and the component what `skein-llm-connection`
  is. Client and component share only the vocabulary; the owner carries calls
  down and answers and hints back.
- **One call, one answer, and its cost:** each `Read` or `Write` ends in one
  `Answer` or `Error`, made of one or a few HTTP exchanges, with the requests
  it cost. The component sends no call twice.
- **Repositories by the forge's id,** which survives a rename or a transfer,
  found first by owner and name (`Locate`). The component keeps each one's path
  and settings in a row, dropped when the forge says it is stale.
- **A dialect** holds both sides of each document (the fakes serve the server
  side), the map from failures to `Error`, deliveries, the setup's documents
  and a pin: Forgejo's a release and its binaries' digests, GitHub's an API
  version. Each call runs as a **call plan**, a small pure machine with no io:
  `begin`, then `heard` until `Done`.
- **Measured and bounded:** a call and an answer each have a measure, their
  strings plus a width per list element. The client admits a call within
  `op_bytes` and checks each answer against its call before anyone takes it;
  a listing keeps whole rows, cut at the answer's bytes, and is read on.
- **Access** (a credential, the user it stands for, a hook's secret) is handed
  at runtime and checked at each forge's start. A Forgejo token lasts until
  replaced; a GitHub App's key signs the tokens that mint installation tokens,
  which the component renews.
- **Webhooks for latency, polling for liveness:** a delivery becomes a hint,
  a reason to read and never a fact. GitHub's come from the App's delivery
  log. The client polls either way, slower while a repository hears.
- **The client keeps and writes, and decides nothing:** a working set the owner
  names, kept up by a listing per repository; fresh reads for decisions; one
  request budget of four classes under the forge's rate; writes in lanes per
  item, one at a time in commit order.
- **Each write at most once:** it carries an owner-made key, a creation in a
  marker in its body, and a recovery class, the forge's guarantee, says how a
  lost answer is found again, after a restart too.
- **A job's state:** waiting, blocked, running or completed, read with no log
  once a wait on CI passes its bound.

## Invariants

- A call has exactly one terminal. One to a forge with no access or stopped is
  answered `NotConnected` at once, cost 0.
- The owner commits a decision's saved rows, progress and outcomes before it
  releases that decision's calls, so a write's attempt is saved before it goes.
- An uncertain write holds its lane until found or settled.
- One user per forge: the component stops a forge whose credential stands for
  another user, and the client refuses a second writer.
- A credential reaches no record, request line, fact, hint or event; git's
  token goes to the owner alone.
- Nothing of a delivery is believed before its body is whole and its signature
  holds, and its answer is queued before its hint goes up.
- Memory is bounded: nothing grows with a forge's history. The kit reads no
  file and no configuration.
- `skein-forge` and the client are `no_std`, lib-only, with no io and no clock.

## Edges

- **The owner's protocol layer** owns the component: settings, limits, the
  listener's address, each forge's access and accepted installations go down;
  answers, hints, git tokens, facts and stops come up.
- **The owner's connector** owns the client as a child domain, runs its calls,
  stores its rows and restores them. What to watch, which effects exist,
  policy and what people see stay its own.
- **Setup** ends with the access the component takes, using the dialects'
  setup documents.
- **skein below:** io, HTTP client and server, TLS and its RS256 signing,
  skein-json's tokenizer, and lib's secrets, HMAC and constant-time compare.
- **The testing area's fakes** serve the dialects' documents.

## Decisions

- A neutral vocabulary, not one forge's API: GitHub's additions (validators,
  the rate's window, `Queued`, a queue and bypass) are optional, so Forgejo
  answers their neutral value.
- The dialects stay modules of one crate sharing what needs no document; their
  field walkers stay apart, since joining them is a redesign.
- Plans do no io, so each is tested against transcripts and canned answers.
- Polling stands alone: a forge does not resend a lost delivery.
- A recovery class is the forge's guarantee, never the owner's choice, and no
  check changes it, since a late copy can pass it. No write is `Keyed`.
- An update is idempotent: every copy leaves its head holding its base, so its
  class rests on no lifetime; a rebase's copy may drop a later push.
- GitHub's hints come from the App's delivery log, trusted by its channel.
- A job log's redirect is followed only to an origin the owner gave, with no
  credential.
- A conditional read replays its kept answer on a `304`, which costs no rate.
- One budget across a GitHub App's installations, taking the least remaining.

## In the code

- `skein-forge`: `api` (`Op`, `Read`, `Write`, `Answer`, `Error`, `Hint`),
  `locate`, `measure`, `marker`, `credential`, `plan`; the dialects `forgejo`
  and `github`, each with its documents, `plans`, `client` and `server`
  sides, `delivery` and `pin`; GitHub's `jwt`, `log` and `redirect`.
- `skein-forge-connection`: `Component`, `boundary`, `Settings` and `Access`,
  `Limits`, `hooks` (the listener), the puller of the delivery log, the
  installations' table and the kept answers.
- `skein-forge-client`: `Domain` with `step`, `fire` and `resume`; `keep`,
  `outbox` (lanes, recovery, finds), `calls` (the budget), `effect_key`.
- Harnesses: `skein-forge-kit` (the machine world's, read by temper's worlds
  too) and `skein-forge-connection-fixtures`.
- Worlds in `skein/tests/forge/`: `machine`, `protocol`, `client`, `dialect`,
  `github` (on the fake, live by opt-in) and `setup`; `conformance` is a tool
  outside the suites that records Forgejo's facts at the pin.

## Contracts

- [`trust.md`](trust.md): access, credentials, an App's keys and tokens,
  deliveries' verification and a job log's redirect.
- [`keys.md`](keys.md): the effect key and the marker written into the forge.

## Open questions

- A real Forgejo's `PullFor` refused `InvalidAnswer` once, cause unknown; and
  whether it answers fewer commits than `total_commits` on a long range.
- A dismissed review: no verdict, or the comment it was (default the comment).
- Bodies past `body_bytes` come empty and keyless.
- An edit in a creation's second reads `Original`, so goes unheard.
- An update's real time against the client's `lifetime`, unmeasured.
- An expired credential reads `Forbidden` until the next start; a wall clock
  a minute off has the JWT refused.
- A job log's origin is resolved once, until io resolves names; a listener
  over TLS waits for skein-tls's server side.
- A heartbeat to prove a quiet repository's hook, or hearing lent within an
  organisation's hook (default: each repository hears for itself).
- GitHub: `Update` carries no head, so it reads one first; a merge-queue
  GraphQL read on every open pull; official reviews by association;
  repository ids past 32 bits are `TooLarge`.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).

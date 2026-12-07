# Connect a coding agent to a local Temper Box

Draft, 2026-12-07. The person starts `temper box` and completes its usual
onboarding. From another terminal they connect Claude Code or Codex to that
Box, without copying a link or going through another screen. This draft is for
review before any implementation starts.

## 1. The command

```sh
temper box connect claude
temper box connect codex
temper box connect codex --data /path/to/box-data
```

- `temper box connect PROGRAM [--data DATA] [--replace-skill]` is a person-run
  setup command. `PROGRAM` is `claude` or `codex`. `--help` describes the
  flags and the owner access they grant. Parse `connect` in `temper` before
  the normal find/start/TUI path; it works with or without a terminal, reads
  no stdin, starts nothing, and does not fetch another binary. Exit 0 when
  verified and installed; 1 for a refused or failed setup, explaining the next
  step on stderr.
- **Exactly one selection.** Resolve the same data-directory row as `temper
  box`: `--data`, then `TEMPER_DATA`, then the XDG data default, with the same
  working-directory rule
  ([directories](../protocol/configuration/directories.md)). Read only that
  Box's locator. No port guess, search, last-used Box, or fallback to another
  running Box. Two Boxes use different data directories; name the one you want
  with `--data`. The config and cache are not selectors. For a fake-backend
  sandbox use the effective data directory reported at its start, not its
  source data directory. `--data` selects a Box; it does not change how it is
  started.
- With no supported live handoff at that data directory: `No live Box handoff
  at DATA. If your Box is stopped, start it with temper box, then try again.`
  Include a hint to use the Box's usual directories, wait if starting, and
  restart on the current release if older. Do not guess which of those
  happened from a missing file. A live Box that reports local sign-in
  unavailable has its own refusal, pointing at ordinary `temper ctl` sign-in
  rather than suggesting printed links for a public deployment. A terminal Box
  still stops when its TUI quits; keep the first terminal running
  ([front](../protocol/setup/box-front.md), section 1).
- On success print the canonical Box data directory and current loopback
  address, the verified party number and display name, its deployment owner
  role and sign-in expiry in UTC, the absolute ctl directory, the installed
  skill path, and: `In Claude Code, try: “Use Temper to show my open work.”`
  (`In Codex, try: …` for Codex). Show paths and display names safely escaped.
  Never print an engine response body or a URL containing a secret; “owner” is
  not a synonym for a read-only agent.
- Write the two commands in the Box quickstart after onboarding, with the
  prompt, `--data`, owner warning, rerun and conflict instructions. Document
  the subcommand in the command reference. The shared `ctl` help page
  distinguishes manual sign-in from Box setup and says a bound wait
  interrupted by a Box restart can be started again, not carried to the
  replacement. Existing unbound `temper ctl DIR sign-in`, `temper ctl skill`,
  the TUI and the browser keep their use. No edits to agent approvals, program
  configuration or MCP registration. Bound-directory MCP support is deferred
  until it can enforce the same binding on every call; it refuses a bound
  directory in this version. Ordinary local stdio MCP still works with a
  manually signed-in, unbound directory.

## 2. Finding and authorizing the Box

The link the Box hands its front is one-time and travels on its parent's pipe;
it is not another process's sign-in. The browser's printed link is
independent. Serve already receives jig's separate `LocalLink` and publishes
it for native clients (the TUI's [directory](../client/tui/directory.md),
section 1); jig draws another when it is spent, and after an expired one is
tried ([jig sign-in](../../../../jig/docs/design/protocol/client/sign-in.md),
section 3). Reuse that capability and existing link exchange. Do not read the
TUI's token, the printed link or logs; do not make a service, mint a different
identity, ask a browser to approve or introduce a new public sign-in route.

- **Authority.** The explicit setup command runs as the Box's OS user. On a
  Box with the existing local owner link enabled and a numeric loopback
  clients listener, that user already has first-owner sign-in authority.
  Connect takes a separate, ordinary jig sign-in for that first owner, not
  necessarily the identity active in a browser. It must confirm `me` is that
  person and a deployment owner before installing anything. The resulting
  agent can act with that owner's authority, including writes. The skill is
  guidance, not a permission boundary; use a separately provisioned role and a
  manually signed-in ctl directory when an agent should have less access
  ([ctl](../client/ctl/README.md), section 7).
- **Managed, live, and named.** Only serve started with the supervisor's
  validated Box pipes ([the box](../protocol/setup/box.md), section 1)
  publishes `DATA/box/connect/live`. It is one bounded private record, without
  credentials: the deployment ID after restore, the actual numeric clients
  address from the listener, and the source of the private local link. A
  public origin, non-loopback listener or disabled local sign-in publishes
  only a live refusal reason, never an address to try. An eligible handoff
  waits for readiness and the first eligible `LocalLink` to be kept
  successfully. A live refusal waits for readiness, not for a link. In front,
  that is the successor to the pipe's private first link; a headless Box can
  publish its first drawn one, including with an assigned port. Don't parse
  startup output or use the pre-restore seed as identity.
- **The live publication is a lease.** A new serve writes the record and locks
  its private temporary inode exclusively before renaming it to `live`. It
  holds that descriptor, with no inheritance to children. A reader opens the
  named regular file without following its leaf, checks ownership and privacy
  on the opened file and parent, and checks for the publisher with a
  nonblocking shared lock probe. Missing, unlocked, superseded, over-bound or
  malformed records confer no authority. A restart always publishes a new
  inode after writing its own link; no old publication becomes live again. On
  orderly shutdown, including a planned restart, withdraw the matching
  publication before listener-close submissions, not after the service loop
  exits. A process death drops the lease even if a file remains. Never clean
  up another serve's publication. Without a usable handoff the Box and its
  existing clients still run.
- **Link storage.** Keep one copy through the existing private `LocalLink`
  writer. On macOS use the file in `DATA`; on Linux use the serving process's
  file under its absolute `XDG_RUNTIME_DIR`. The locator gives enough
  information to derive that exact filename from the serving path spelling,
  not from either the canonical binding key or the connecting terminal's
  environment. Without an absolute runtime directory on Linux, put the managed
  link in a fresh 0700 directory under the system's temporary directory,
  outside the backed-up deployment; publish only that generated directory
  identifier and close/remove it on stop. A stale copy after a crash has no
  live lease, and the next serve does not reuse it. These are the only locator
  sources accepted. Check the owner, mode and file kind on opened descriptors
  and validate the locator around reading; the URL must name that lease's
  loopback address and no public origin. Never read a printed or asked link
  from a log, even as a fallback.
- **Trust boundary.** The lease selects a live Box; it does not
  cryptographically authenticate the TCP peer. Use the existing local ctl
  trust model and check the same named, still-locked publication before
  opening each socket and again after connecting before any credential-bearing
  send on that socket, for both ctl read and act transports. Stop on change,
  including between sign-in and `me`, and recheck before reporting success.
  This rejects ordinary stale-file and recycled-port cases, not a hostile
  listener racing a crash or another process running as the same user. Do not
  infer trust from a port guess, forwarding, or a publicly named origin.

## 3. The ctl directory and reconnect

- Make one dedicated directory per Box, shared by the two supported programs,
  under `${XDG_STATE_HOME}/temper/ctl/boxes/`, or
  `$HOME/.local/state/temper/ctl/boxes/` under the same XDG rules as the TUI
  ([directory](../client/tui/directory.md), section 1). Key it by a digest of
  the canonical absolute effective data directory and the restored deployment
  ID, not by port, Box boot or release. The private binding record names both.
  A recreated store at an old path is a new binding, not license to use an old
  token or send an old kept request. Never adopt an existing unbound directory
  or share the TUI's. Bound directories have no ordinary `address` or `token`
  that an older ctl could use. Use ctl's existing kept-request format at a
  bound-only filename, not the legacy `store`, so even a manual sign-in from
  an older build cannot pick up those requests. Current ctl refuses mixed
  layouts; a missing or unreadable binding in the managed namespace is a
  refusal, not unbound mode. Directory mode 0700, files 0600, writes durable
  in ctl's usual way.
- Check the target skill for conflicts before changing the sign-in. Serialize
  setup and credential writes using ctl's directory lock ([ctl command
  line](../client/ctl/command-line.md), section 1.3). If a credential is
  already kept, use the same typed read as `temper ctl DIR me` with an empty
  in-memory request store. If its live party is the bound person and is still
  a deployment owner, reuse it unchanged, including its expiry. Only an absent
  token or an engine answer that it is signed out permits a new sign-in.
  Unreachable, busy past the deadline, out of date, wrong party or wrong role
  is not a reason to clear a token or mint another. Report the reason instead.
- **A new sign-in** gives only the private local link to the existing jig
  exchange in memory, no held token. Do not run ctl's ordinary sign-in
  orchestration, which can load kept requests. The setup has one 30 s network
  deadline. An explicit not-ready or busy answer can retry that link within
  the deadline; a definite used or expired can wait for and retry a changed
  link under the same lease. Unknown is terminal: it does not prove expiry. An
  unanswered exchange may have committed; stop and say a sign-in may already
  occupy a slot. Do not retry on a lost exchange as the ordinary jig client
  does, not even with the same link. Full reports when there is room, never
  evicts a sign-in. Keep the link and new bearer out of errors, traces, argv,
  environment, skill, and stdout.
- **Commit after verification.** Keep the new bearer in memory through the
  same typed `me` read and require the party in the sign-in answer, the bound
  party if already set, a person, and deployment owner access. No replay or
  other tool dispatch in either read. After verification, keep party and
  bearer together in one atomic private authorization record, apart from the
  binding and existing request store. `sign-out` clears the bearer but keeps
  the party. A failed verification or a crash before this write leaves no new
  callable credential; a sign-in made but not kept may occupy a slot until
  expiry. A write that fails before publication leaves the previous record
  intact. If rename succeeds but the directory sync fails, a rerun verifies
  the visible authorization and establishes durability without minting again.
  No skill is installed until authorization is durable and verified. Do not
  delete or replay the directory's kept requests during setup.
- **Later calls.** All bound CLI paths to the engine, including `--call`,
  sign-out and recovery, use the lease, not a remembered address. One
  publication and address for the duration of a call; check before each
  connection and before its credential-bearing send as in section 2. Gate tool
  dispatch and kept requests on the typed `me` proving the matching person and
  deployment owner role. In particular do not give jig the kept requests at
  startup before that check: becoming live could send them before ctl sees
  `Ready`. `pending` remains offline. Another publication during a call stops
  it without sending again there; a new call can use the current locator for
  the same deployment. Different deployment, even at the same port, is
  refused. `sign-out` is allowed; ordinary `sign-in` and asked `link` are not
  offered on bound directories. Unbound directories keep the existing rules.
  These limits prevent accidental retargeting and automatic renewal; they do
  not restrict what an owner can do with the credential.
- Rerun after expiry or revocation; the skill points at the same directory on
  the same Box and tells the agent to stop and ask the person if signed out. A
  Box restart or compatible upgrade does not end a live jig sign-in ([jig
  people](../../../../jig/docs/design/domain/people/README.md), section 3);
  rerun verifies it and refreshes the installed skill for the current release.
  If skill writing fails after verification, tell the person that ctl is
  signed in and to rerun to finish installation. No success until both steps
  have completed.

## 4. The installed skill

Use `temper ctl skill`'s program-folder resolver, release stamp and atomic
publication of the Temper skill file ([ctl command
line](../client/ctl/command-line.md), section 1.1;
[documentation](../protocol/documentation.md), section 4.1). Claude uses
`$CLAUDE_CONFIG_DIR/skills` or `$HOME/.claude/skills`; Codex uses
`$HOME/.agents/skills`. No other files in those folders change. Bound
rendering changes the generated head only; it retains the two front-matter
fields and the compiled `ctl` page. The head names the bound Box's absolute
ctl directory and says to use it wherever the page says `DIR`, for example:

```sh
DIR='/path/to/private/ctl-directory'
temper ctl "$DIR" me </dev/null
```

Render a shell-quoted literal, not a second placeholder, and refuse a path the
bounded skill cannot represent safely. Do not include an address as authority,
a secret, or `--replace-skill` in instructions to the agent. The head says
only the person runs setup again. The unbound skill renderer continues to tell
the agent to ask the person for a directory.

- A missing skill is installed; an unedited generated skill for the same
  binding is refreshed, even if its release stamp is old. A skill bound to
  another Box, a standalone skill, or an edited/unknown file is left alone.
  Name the file and explain that `--replace-skill` replaces this program's one
  Temper skill, without changing either Box or signing the old directory out.
  It is an explicit choice of which Box this program's personal skill uses;
  there is one slot per program. An already-loaded agent may need a new
  session to read the new skill.
- Mark a bound rendering outside YAML with its binding ID and a digest
  covering all its bytes except the digest field itself. This distinguishes
  unedited managed output from edited text without an extra file or a
  credential. Both Temper installers serialize publication in the checked
  destination directory. Creation expects no file; replacement expects the
  same regular file contents checked at preflight, even with
  `--replace-skill`. Refuse a change found on final recheck; never follow a
  link at the skill's filename. An editor that does not take Temper's lock can
  race that recheck. Keep the existing installer's atomic rename and sync: a
  failure before rename leaves the previous complete skill, and a failure
  after rename can leave the new one visible with durability unknown. `temper
  ctl skill` without a Box binding remains a separate, explicit install
  command.

## 5. Implementation and proof

- **Box serve and locator:** use the existing serve-side `LocalLink` delivery
  and private file machinery, plus the small live locator. Keep the front's
  pipe and browser link untouched. Focused shell checks: selector precedence
  and effective paths, bound IPv4/IPv6 and headless assigned ports, Linux
  fallback, distinct stores, privacy and malformed files, stop order, stale
  leases after crash, and restart. Exercise no publication for standalone and
  a reason-only live refusal for public, non-loopback and disabled sign-in.
  Test publication failure without disturbing the Box.
- **ctl setup:** reuse ctl's sign-in exchange, `me` read, file and lock
  machinery, not a shell script. Focused scripted shell tests cover first
  connection, live credential reuse with unchanged expiry, renewal on
  signed-out, party/role mismatch, capacity and link rotation, lost sign-in
  answer with no second mint, failure between sign-in and verification, and
  interrupted authorization publication. With a stale or replaced locator,
  including replacement after connect but before send, assert no credential or
  kept act goes to an unchecked socket on either read or act paths. Cover
  pending-request isolation, no automatic renewal on a regular call, refusal
  by older/unsupported invocations, and absence of fixture secrets from
  stdout, stderr, logs, invocation data and skill.
- **Skill and help:** extend the generated-skill steps and installer tests for
  each program's path, safe quoting, help example parsing, the size bound,
  same-binding refresh across releases, conflicts, explicit replacement,
  linked/unsafe leaf, and an interrupted publication. Do not launch either
  coding program.
- **One process-tier story**, built while implementing and run after landing
  under the repository's test-tier rule: a scratch terminal Box with fake
  backends, onboard as usual; invoke from a separate process with supplied
  test home/state and real Box binaries; run `temper ctl DIR me` independently
  and find the identical verified party. Re-run without increasing the sign-in
  count; stop and restart on the same store and use the same directory; select
  a second Box explicitly and check the conflict before replacing. The other
  Box's records and the browser/TUI sign-ins are unaffected. No real model,
  forge or user credentials are needed.

## 6. Open questions

- **Authorization.** Accept first-owner access for the explicit local command,
  under the existing same-user local-link and loopback HTTP trust boundary?
  Recommendation: yes for this version, with the owner warning in help, docs
  and output. Require authenticated local transport instead if a hostile local
  TCP peer is in scope; a locator alone cannot provide that. A separately
  provisioned service or browser approval gives a different authorization flow
  with additional setup.

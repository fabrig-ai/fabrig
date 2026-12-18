# The client and hearth's faces: unbuilt

What hearth's client design ("The client", its README, and its status file), "The faces and the wire" (wire.md) and "Standalone mode" (standalone.md) asked for and the code hasn't built. One line each; the map is [`README.md`](README.md).

## The client's commands

- `hearth build` runs its layers' steps (fetch, mmdebstrap, verify, place, the software and config steps) in a store that is a btrfs subvolume, printing each layer found or built with its costs, and its steps' start and end as progress (client README; its status).
- `hearth diff --running [--target <t>] [--suggest]`: the running slot against its record (packages, files, units, users), with drafted task fragments (client README).
- `hearth status [--check]`: each target's slots, the four facts, the last trial, drift, how a prepared slot would be activated and why not live, the desired revision, the pass and the hold; `--check` exits 1 on a fall back, drift, a refusal, a failed pass or a hold (client README; standalone.md).
- `hearth revision` shows the desired revision, or under an engine its last order (client README).
- `hearth revision set <commit> [--bundle <file>]` sets the desired revision, importing a git bundle first into the builder's clone (client README; standalone.md).
- `hearth revision bundle <file> [--repo <path>] [--since <commit>]` commits a working tree to an object on no branch and writes it as a git bundle (client README).
- `hearth revision follow <branch> [--every <d>] [--trial auto|manual]` follows a branch, polled at least a minute apart (client README; standalone.md).
- `hearth containers [--only <c>… | --all | --none]` shows, or on a development machine sets, which of its spec's containers it runs (client README; standalone.md).
- `hearth prepare [--at <rev>]` prepares the inactive slot, keyed by target and revision, `--at` defaulting to the desired revision (client README).
- `hearth trial [--how auto|live|full]` tries the prepared slot, conditional on the facts it read, returning once the activator has taken the trial; `--how live` exits 1 with the failing rules when not eligible (client README).
- `hearth rollback` rolls back to the other slot, conditional on the facts read, and while live is the live fall back (client README).
- `hearth hold [--reason <text>]` and `hearth release` hold and release convergence (client README; standalone.md).
- `hearth retry <target>` clears the target's refused prepare keys (client README; standalone.md).
- `hearth credential <file>` replaces the builder's read credential for the repository (client README).
- `hearth bootstrap` partitions, formats and makes the first slot, with its arguments: `--disk`, `--wipe`, `--target`, `--repository`, `--repo-credential`, `--revision`, `--every`, `--trial`, `--secrets`, `--operator`, `--accept-mutable`, and `--engine`, `--trust`, `--credential` (client README; its status).
- `hearth retarget <target> --revision <commit> …` gives a development machine cloned from a base image its target (client README).
- `hearth secrets import <path>…` writes the secret store with the activator's code, conditional on the index read, prints declared secrets present or missing, then asks the steward to read its facts afresh (client README).
- `hearth identity` prints the public halves of the machine's identity (client README).
- `hearth logs [--unit <u>] [--since <d>] [-n <lines>]` reads a bounded journal window through the steward (client README; wire.md).
- `hearth shell [a|b | --snapshot <class>@<seq>] [-- <argv>]`: a read-only view of a slot or snapshot in new mount and PID namespaces, as `nobody` with only `CAP_DAC_READ_SEARCH`, refused on a slot being prepared (client README; its status).
- Verify that ambient capabilities survive `setpriv --no-new-privs` and the exec of the shell (client README).
- `hearth snapshots [--target <t>]` lists each class's snapshots (client README).
- `hearth restore <entry> | --class <class> --from <seq>` restores from a snapshot, conditional on the class's UUID, then reboots (client README).
- `hearth artifact <repository> <recipe> [--at <commit>] [--build]` resolves a recipe to its key and pin, and builds it (client README).
- `hearth dev up`, `apply`, `shell`, `diff`, `list`, `down` and `image`: the development loop on a development host, driving `incus`, with the crates `hearth-client-domain-dev`, `hearth-client-protocol-incus`, `hearth-client-fake-incus` and `hearth-client-dev-world` (client README; its status).
- `--target <t>` names a host's container for `prepare`, `trial`, `rollback`, `restore`, `snapshots`, `shell`, `secrets import`, `identity` and `logs` (client README).
- Under an engine, the commands that change slots or the desired revision exit 69 (client README).
- `render --at` defaults, on the daemon's clone, to the desired revision's commit (client README).

## The client's output, socket and in-process rules

- Tables for people for the other commands' records (slot rows, identity rows, journal entries), keys cut to 12 hex digits and ages as durations (client README; its status).
- Exit 77, not permitted: a peer whose credentials don't allow the command, or a root-only command run by another user (client README; its status).
- The steward's socket `/run/hearth/client.sock`, mode 0666, carrying skein's channel with magic `hrtc`, the client as initiator with an empty credential (client README; its status).
- Peer credentials by `SO_PEERCRED`: root and the configured operator uids run every command; any other uid runs `render`, `diff` (not `--running`), `status`, `revision` to read and `identity` (client README; its status).
- The socket admits at most `clients` connections (8 to start), one request in flight each; one beyond is refused and the client exits 75 (client README).
- The client tries the socket first and runs `render`, `diff` and `build` in-process only when no daemon answers, and never opens a daemon's store (client README; its status).
- The `--proxy <url>` option, the HTTP proxy for a build's fetches; the service accepts one but the argument reader refuses the option (client README; its status).
- Root-only commands (`bootstrap`, `retarget`, `secrets import`, `shell`) run in-process as root, checking the effective uid first; `bootstrap` spawns a steward over a link as the activator would (client README; its status).
- Under an engine, `secrets import` is refused except as part of `bootstrap` (client README).
- `hearth-client-world`: the client's protocol layer against the steward's domain on the fake machine, from scripted peers with given uids, checking records and codes, that readers never change state, conditional commands refused when facts move, and the same records in-process and over the socket (client README; its status).
- Question: admitting operators by group needs the peer's supplementary groups (`SO_PEERGROUPS`, to verify in skein's Unix sockets); until then, operators are uids (client README).

## Standalone mode

- The desired revision in the steward's state, surviving restarts: target, repository, a commit, a branch polled every interval or a commit from a bundle, the trial policy, a development machine's container selection, who set it, and a generation bumped at every change (standalone.md).
- A bundle's commit is fetched by a builder's job into its clone as `refs/hearth-dev/<commit>`, keeping the last 16 such refs but never the desired one (standalone.md).
- `trial: manual` stops each pass at a prepared slot until `hearth trial`, live changes included; `auto` tries at once (standalone.md).
- The steward's state records: the desired revision, the mode, operators, the engine's address, trust and credential, the hold, refused prepare keys, the last pass, orders until acknowledged, and the rings of signals and check history (standalone.md).
- Every pass names the generation it serves, and one for an old generation stops at its next stage (standalone.md).
- The convergence loop in `hearth-domain-converge`: waiting, fetching, rendering, comparing, re-blessing, building, preparing, trying and blessing, its fetch, render, build and live plan as a builder's jobs (standalone.md).
- A slot equals the spec when its prepare key matches: output key, slot parts' digests, identity and secret store generations, and the trial window (standalone.md).
- Re-blessing first: while the running slot is not the default, the pass blesses it again, even under a hold (standalone.md).
- The desired output and the slots' outputs are pinned against collection (standalone.md).
- Compare before building, and reuse a prepared, untried slot that holds the spec (standalone.md).
- The pass ends at the reboot; the new slot's steward blesses only after its builder has rendered the slot's own revision, so a broken release cannot bless itself (standalone.md).
- A failed unit the target lists in `bless.ignore_failed` does not fail a trial (standalone.md).
- Activation is the cheapest that covers the change: live when eligible, else a soft reboot or a one-shot reboot; a live bless ends the pass converged with the base still the default (standalone.md).
- One target at a time, one prepare and one trial per machine at a time; containers first, the host last (standalone.md).
- A slot-changing client command while a pass prepares or tries is refused as busy (75); one during fetch, render or build stops the pass at its next stage (standalone.md).
- A client's `render`, `diff` or `build` waits as a job in the steward's queue, in the machine's lane (standalone.md).
- Failures classed operational, configuration or refused, each with what follows (back off, wait for another commit or import, refuse the prepare key), a crashed job classed by its job (standalone.md).
- Backoff for operational failures only, jittered, doubling from 1 minute to an hour, reset on convergence or a new desired revision, separate from a branch's poll (standalone.md).
- Refused prepare keys kept, the last 16 with why and when, never tried again on their own and never covering the running slot; `trial` or `prepare --at` acts on one when asked (standalone.md).
- A revision that crashes a builder ends after one retry in a wait or a refusal, the steward staying up and reporting it (standalone.md).
- A failed pass is a fact and an event with its stage and typed reason (standalone.md).
- The local hold: no new pass, a pass in flight stops at its next stage, a trial still ends, kept across reboots with who, when and why, and the operator's own commands still work (standalone.md).
- A roll back refuses the prepare key it rolled back from, so the loop doesn't try that slot again (standalone.md).
- A rotated secret is a new slot of the same output: the secret store's generation, a number, changes the prepare key, and the next pass prepares and tries without a build, never live; a fallen-back rotation refuses only its own key (standalone.md).
- Containers: each a target of the host's revision, built in the host's store, compared on its own, tried live or by a restart on its new root, blessed in the same pass, its first slot prepared by its host, and removed when the spec no longer places it, its data kept (standalone.md).
- A development machine's container selection, set by `hearth containers`, `retarget` or `hearth dev up`, refused on machines that don't accept mutable targets (standalone.md).
- The standalone world: steward, builder and activator on the fake machine with a fake forge, drawing commits, failing steps, crashing builders, power cuts, hangs, imports, holds and live trials, with the loop's invariants (wire.md).

## The wire to an engine

- The daemon's faces: the steward serves the client's socket and dials an engine, with `hearth-domain-converge` holding the desired revision and orders from either face as the same domain records (wire.md).
- The wire is skein's channel over TLS, dialled out by the steward (never the activator), its address and trust in configuration, its timers in `hearth-protocol-wire` (wire.md).
- The hello comes first on every channel: facts read afresh, versions, costs and the answers not yet acknowledged, with durations only, never times; bounded by the limits (wire.md).
- After a reboot the hello tells whether an activation held, fell back or never began; a live activation drops the channel once, a container's drops none (wire.md).
- One credential per machine, presented when the channel opens; a machine's configuration names one plane (wire.md).
- Secrets under an engine come from the plane's store (wire.md).
- Orders, each with the engine's key and an attempt: prepare (keyed by target and revision, with an expected output key, a newer one superseding), activate (conditional, answering `begun`, its bless optionally held), bless (releasing a held bless), roll back, restart a unit, restore, and build an artifact (wire.md).
- A container's orders reach its host's hearth, which acts for it (wire.md).
- Every order's key, attempt and stage recorded before it acts and kept with its outcome until acknowledged; one slot-changing order per target at a time; policy is the engine's (wire.md).
- hearth dials at startup and redials with a jittered backoff from 1 second to a ceiling; attempts are fenced; losing the channel is survivable; liveness is the dial (wire.md).
- The messages: `Hello`, `Facts`, `Event`, `Answer`, `ReadAnswer`, `Order`, `Acknowledge` and `Read`, refusal reasons 256 to 258, an output cap sized from the limits, records versioned by the agreed version (wire.md).
- The typed catalogue of facts (machine, release, slot, boot, live, trial, activation, data, snapshots, drift, identity, secrets, desired, pass, hold, store, costs, orders, units, check, alarm, backup, fault, artifact) and events, each with who knows it (wire.md).
- Telemetry on demand: paged `Read`s of the journal, signals, checks' history and facts, at most `read_bytes` a page, bounded at both ends, the steward reading the journal in `systemd-journal` (wire.md).
- Bytes by digest: layers' change sets and blobs by HTTP GET from the plane's peers and caches, with ranges, verified by digest and tree digest from the machine's own engine, served by `hearth-protocol-http` (wire.md).
- Generic at the wire: an engine sees targets, revisions, outputs by key, parts by name and digest, slots and the four facts, activations, units, checks, drift, data and costs, never Debian's terms (wire.md).
- The wire's world: a fake engine that dials, orders, resends, loses acknowledgements, drops channels and reboots the fake machine, with the wire's invariants (wire.md).
- Question: machine identity, a credential issued at bootstrap or a client certificate (wire.md).
- Question: secrets under an engine, sealed to the activator's key and relayed by the steward, or fetched by the activator itself (wire.md).
- Question: where the wire's credential lives, in the steward's state or lent by the activator (wire.md).
- Question: a break-glass hold, whether a person on the machine may hold convergence against its engine's orders (wire.md).
- Question: resolving the engine's name while running rather than at startup (wire.md).
- Question: the liveness timings and backoff ceilings' starting values (wire.md).
- Question: whether bytes by digest need TLS within a plane (wire.md).
- Question: whether an engine issues the repository's read credential with the machine's identity (wire.md).
- Question: whether `trial: manual` grows a maintenance window (wire.md).
- Question: whether a manual machine applies live changes at once and waits only for reboots (wire.md).
- Question: changing a machine's mode between standalone and an engine without a new bootstrap (wire.md).

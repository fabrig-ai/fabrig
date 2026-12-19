Contract: what a host and the smith agent it spawns promise each other across processes, and how credentials reach a run; hosts that run smith's agent (temper's worker, smith's local host, jig's hosts) and the agent process depend on it.

# Hosts and agents

The vocabulary a host and a run share, and what each owes the other when the agent is a process of its own. The area's map is [`README.md`](README.md); the channel's frames, records and limits are the protocol layer's ([its map](../protocol/README.md)). A host that runs agents in its own process, through the inline agent, keeps the same vocabulary and order; what only a process has (the watchdog, the exit evidence, signals) is no part of it there.

## The contract

What a host and a run say to each other, in order.

Down, from the host:

- **the start** first: the charter, the workspace, the
  transcript and the calls answered after it, the messages that
  triggered the run, credential grants, an activation number, the
  run's identity, and, if the host wants its words as they come, the ask
  for live content: one boolean for each kind (`text`, `reasoning`,
  `input`). The transcript is the current window's turns only:
  those from the last turn that opens a window, as each told turn says. The identity is opaque, of the size the vocabulary seals; the host keeps it the same across
  the run's starts, resumes included, or gives none and the run mints
  one. Each conversation of the run carries it with a thread number of
  its own, main's being zero;
- **messages,** named, in order;
- **answers** to the run's calls: host tools' (text, as a result or an
  error), deliveries', busy, unavailable, withdrawn, too
  large;
- **credential grants,** refreshed;
- **acknowledgements** of turns, when the host keeps them;
- **a cancel,** at most one.

Up, from the run:

- **admitted,** or a refusal;
- **messages refused,** each typed: too large as the run reads it, the
  inbox full, a name in use, or the run ending;
- **calls,** each named by the run and answered once, also once the run
  has withdrawn it; **withdrawals;**
- **turns,** numbered from one, consecutive, each with its cumulative
  spend, the last message read, and whether it opens a window: a window
  turn, or a conversation's first;
- **facts:** lossless inside the agent's process, where the event stream
  keeps them all by default; on the channel, projected for liveness, and
  dropped and counted as not projected when there is no room, never
  holding the run;
- **live content,** at the ask: pieces of what the run's main
  conversation streams before a turn commits, each with its turn, retry,
  kind and offset. It is not a fact and
  never enters the host's domain: the domain stays content-free, and the
  host's half of the protocol (`smith-host-protocol`) decodes each piece
  and hands it, naming the run, to the host's owner, beside the domain.
  It is best effort and may show a gap, and a piece never follows its
  turn's record. In process there is no channel: the LLM
  component the host's root owns reads the ask from the host and hands
  the deltas to the host's owner directly;
- **long operations:** the run's checks, each LLM completion, each
  command until it ends or is answered `running`, and each `job` call's
  wait, each with its span, bounded by the limits,
  and its end;
- **waiting,** with the last message read, if any: a run awaiting its
  first message has read none;
- **notices** about accounts: a credential unauthorized; an account
  limited, with how long until it may be used again when its provider
  said; or an account refused, with the provider's code;
- **the answer,** its last word, with its turn count, its spend and the
  last message read, the final fence.

Messages:

- **Each message ends once,** at one of three terminals:
  - **read:** a turn's last message read names it or a later one.
    Messages are offered to the LLM in the order they were sent, so one
    name, the fence, covers every message before it;
  - **refused** at admission: too large as the run reads it, the run's
    inbox full, a name already in use, or the run ending;
  - **unread:** the run answered without reading it. The answer's fence
    says which; a message is never read after the answer.
- **A start's messages** enter the run's inbox at admission, before any
  message sent after the start, and the run opens on them.
  A host that has the first message before it starts a run carries it
  so; one that starts a run before it has a message relays it later.

What a host owes:

- **Each call name is decided once.** A call asked again with the same
  name gets the answer the first had, from the host's record, never a
  second decision. A host that cannot keep that promise
  (one without a durable record) must offer no host tool that writes.
  Names stay distinct across a run's starts: each start has a new
  activation number, never reused, which every name carries.
- **A delivery is never abandoned.** One in flight runs to its end, which
  its deadline bounds, and is answered with what it did, so one that
  landed is reported landed. A save is a delivery here.
- **Nothing written after a stop.** The host touches the workspace only
  once the run and everything it started are gone, but for the delivery
  it asked for.

What breaks the channel's rules, an agent failure: a call name reused
while in flight, a turn out of order, a spend that falls, a fence that
goes back or names a message never sent, the end of a long operation
never begun, a count in the answer that is not the turns told, anything
after the last word, a payload beyond the limits, or a message that does
not decode.

## The channel

- **Framed,** one channel per run, over the streams its host makes: a
  spawned agent's standard input and output, or a connection. Both halves
  are smith's (`smith-protocol-channel`, `smith-host-protocol`), and a host
  owns its half as a component of its protocol layer.
- **Versioned.** Each side speaks one version and says it in its
  opening; with a peer of another, the run ends before its start is
  read. The charter and transcripts carry versions of their own. Every
  format is pre-release: one version at a time, and none read but its
  own.
- **Payloads are smith's vocabulary, as values:** a charter, a
  workspace, a transcript and turns, calls and their answers, results.
  A host's domain holds them as the vocabulary's typed values and never
  encodes or decodes them, since a domain never parses. Bytes belong to protocol layers:
  `smith-host-protocol` encodes a spawned agent's start and decodes what
  it tells, and a host's store encodes the
  turns it keeps (`smith-transcript`). A host that prepared a charter
  elsewhere (temper's engine) decodes it in its own protocol layer as it
  reads it, like any input, and adds the workspace it prepared. Only a
  host tool's input stays the bytes the LLM wrote, for the host's own
  protocol layer to read.
- **Live content bypasses the domain.** The host's half decodes a piece
  as it arrives and gives it to its owner, the host's root, with the
  run's name. `smith-host-domain` is not told, holds no content, and
  needs none to supervise: a piece counts as progress for the watchdog
  like any record the half reads.
- **Bounded.** Every payload has a limit, sealed by its value
  constructor; a host's limits may be smaller, never larger.

## Supervising an agent process

`smith-host-domain` is the child a host embeds to run agents. It knows
agent processes and the channel's rules, and nothing of the host's
policy.

- **Spawned within a deadline,** in a process group of its own, with an
  environment holding no credentials: what the run's LLM calls need comes
  as grants on the channel. A run on a program source has that source's
  configuration directory in its view, and no other login. A run whose agent could not be started
  fails as such. One whose agent exited 75 before its channel opened, its
  kernel refused for want of its host's memory, ends `NoRoom` instead, with the same tail as its detail: no
  resources remain, and whether a later start finds room is the host's
  to decide.
- **With its host's reach and environment, where it gives them.** A
  host's launch may carry a reach, which the spawn takes whole to io, so
  the kernel holds the agent's tree to it, and an environment, which is
  the agent process's own. Both are the
  host's: the host domain reads neither, and a spawn io refuses for its
  reach is an agent that could not be started, its detail io's words.
- **Gone only once gone:** its process exited, its tree empty, which io
  proves, and its channel read to the end, so what it said before it went
  is heard.
- **A watchdog on progress.** Every message from the run counts as
  progress; silence past the no-progress deadline stops the run. The
  clock pauses while the run waits for a message, having read every one
  sent to it; while a call waits for its answer, which the run's own
  deadline for it bounds; and while a turn waits for room to be sent. It stretches to the span of the long operations the run
  reports (its checks, its LLM completions and their waits out of a
  rate limit, its commands, its `job` calls' waits, a completion's wait
  for a grant),
  each bounded by the run's own deadlines, until the run
  says each is done. A job that runs on between calls is no long
  operation: the run reports the calls that read it. What
  silence remains is the run's own steps and io's short operations, and
  the no-progress deadline exceeds the longest of their deadlines. A separate bound covers
  wall time.
- **The no-progress deadline is derived from the run's own bounds,**
  never configured: the longest of the silence bound (io's short
  operations and the run's own steps: `file_timeout`, io's `close`, the
  event stream's `write_deadline`), the profile's `tool_deadline`, and
  each declared endpoint's `head` plus `idle`; plus one io `close`, the
  margin for the report that ends the silence. So a tool call within its
  deadline, and a model turn within its endpoint's bounds, is never
  stopped for silence, whether or not it writes output or reports a long
  operation (a program's own tools report none), and a run with no call
  running and no turn coming is stopped once it has been silent past the
  longest of them. `host_limits`, the host's share of the profile, computes it from the profile, the agent's
  limits and the endpoints' declarations (smith's `EndpointLimits`, the
  `limits` of `smith-domain`'s `Config`), each term checked, an overflow
  refused as `derived` naming `no_progress`. At the `standard` profile,
  whose 20-minute `tool_deadline` is above every shipped endpoint's
  `head` plus `idle`, it is 20 minutes and 5 seconds; at a 60-minute
  `tool_deadline`, 60 minutes and 5 seconds. A long operation's span
  still stretches it, as above, and its pauses still hold.
- **Cancel, then kill.** A cancel goes down the channel first, and the
  run winds down on its own; past a grace the
  process tree is terminated, then killed. Wall time ends the same polite
  way; a broken rule, no progress, or a channel hung up while the run is
  live terminate the tree at once. The host's `Signal::Kill` is only ever
  that last step, a terminate's grace passed, so whoever carries it down
  to io names it `Grace`: the host
  process adapter's `signal` takes the reason beside the signal, and a
  terminate goes down named `Unknown`.
- **The kit's terminate follows its cancel.** An agent whose channel is
  open leaves a termination signal to its host until it has heard the
  host's cancel. So wherever the kit
  terminates a live run's tree to which it has not sent the cancel, a
  broken rule, no progress or a parent's drop, it sends the cancel down
  first, in the same step, where its half still writes, and otherwise
  closes its half, so that the agent takes the signal as the cancel.
- **A signal the agent heard is its parent's to decide.** The run's
  `signalled` reaches the kit's parent
  once, `parent::Request::Signalled { host_run, signal, from }`, `from`
  the sender's process id where the system names one: a notice owing no
  terminal, which counts as progress as any record does, and changes
  nothing the kit supervises. The parent decides: temper's worker
  leaves the run to its own stop and writes a line; smith's
  local host writes it to its log and goes on. So a stray signal, as a
  service manager's that signals every process of a unit, never cuts a
  run its host means to keep.
- **Drain, then cancel.** The parent may ask a run to stop at the end of its current turn, as a host does that stops for a while and means to resume it: the kit sends the drain down the channel once, and arms no grace for it, so the watchdog and the bound on wall time hold as ever, and the run answers when its turn ends. A stop that follows is the ordinary cancel, its grace counted from the stop; a drain asked after a stop, or twice, is ignored; one asked before the agent's start has gone down follows the start, in order. The inline agent takes a drain alike, as its run's. A parent whose start asked for parts may give the drain a grace, which the kit carries down as it is: the run then answers at its answer, the calls in flight cut after the grace, and the kit still arms nothing for it.
- **An answered agent exits on its own.** After its answer, the agent
  closes everything it owns and exits once each has settled; only io's
  close deadlines bound that, and they make its teardown bound. The host's exit grace is derived from
  that bound and exceeds it, as a supervisor's does, so an agent
  that keeps its contract is never signalled. Past the grace, its tree
  is terminated, then killed.
- **An agent whose host is gone ends on its own.** Its host is its only
  reader: once the host is gone, nothing hears the run's turns or
  answers its calls, and nothing will stop it. So the agent stops
  spending and exits by itself, leaving what its host kept for the next
  activation.
  - **Gone** is either of two things. **The channel's end:** its input
    read to its end, or a write to it failing; the loss of either half
    is the loss of the channel, and the agent abandons the other.
    **The host's silence:** the agent waits on its host and hears and
    sends nothing for the link's no-progress deadline, `no_progress`
    above, the figure its host times it by, which the agent derives from
    its own configuration with the same `host_limits`. It waits on its
    host while frames are queued that the host does not take, while a
    turn or a part waits for the host's acknowledgement to make room, and while a call it withdrew waits for its answer. Each
    record read from the host and each frame the host takes starts that
    clock again. A host that owes nothing is never silent, as one that
    keeps a run waiting for its next message: over pipes a host sends
    no keepalive.
  - **Then cancel, grace, drop,** with the agent its own host. The run's cancel: no completion or tool call starts
    after it, the calls in flight are cut, the calls to the host are
    lost, and the turns held for the host are released unacknowledged.
    The host's `cancel_grace` for the run to answer. Past it, the run is
    dropped: its domain hears nothing more, and its
    completions are cancelled and the process trees of its commands and
    checks stopped. Nothing more goes to the host: the channel's streams
    are aborted, never finished. The rest closes as after any answer, and a drop aborts those closes too.
  - **Within `orphan_exit`** of the loss: the link's `cancel_grace` plus
    its `exit_grace`, what its host would
    have given it from a cancel to its exit. Its answer is never sent;
    standard error's last line says why, the channel ended or the host
    was silent; and it exits with failure.
  - **What stays** is what its host kept: the turns it acknowledged and
    the parts it kept are the next activation's, and the workspace is as the cut left it, for the host's next
    start to save.
- **How the agent ended** is evidence, not a guess: its end carries
  `exit`, the code it exited with or the signal that ended it, and
  `forced`, whether the kit had to end it (no, terminated or killed). A
  forced exit after the run answered, whatever its answer, is a warning
  for operators, never the run's failure or a change to its outcome.
- **Messages' terminals.** The kit refuses, typed, at its entrance a
  message the run could not take: too large as the run reads it (its
  label, a colon and a space, then its text), more unread messages than
  the run's inbox holds, a name in use, or a run that is ending. It
  checks with the run's own arithmetic, so the run's refusals, which it
  hands up the same way, are rare. It follows the fence in turns, waits
  and the answer. When the answer or the agent's end is known, it tells
  its parent once which messages it relayed were never read.
- **What it hands its parent:** the run's calls, turns, waiting, notices
  and answer, in order; the unread names, once; the agent's failures,
  typed (not started, exited without answering, broke the rules, said too
  much, no progress, wall time), each with bounded detail for operators,
  such as its error output's tail, never shown to an LLM; and its end,
  with the exit evidence. An agent that panics ends its error output
  with the panic's `panicked at` line and message, after the backtrace, so the tail keeps them when that
  closing text fits its bound, however long the backtrace before them.
  A closing text larger than the bound is itself kept as a tail.

## Turns held for the host

- **Kept until acknowledged,** when the host keeps transcripts durably,
  as temper does: a turn is held until the host says it is safe, and a run
  may have a bounded number of turns, and bytes, unacknowledged. Past it,
  the host stops reading the run's channel, and the run waits until there
  is room, its watchdog paused.
- **Before the answer.** The answer says how many turns the run took and
  is sent after them.
- **Held by the kit.** `smith-host-domain` holds each turn for its parent
  until the parent acknowledges it, as temper's worker holds them across
  its own channel's losses; a host that keeps no transcript acknowledges
  at once.
- **A turn the host cannot keep is never acknowledged.** An
  acknowledgement means durable. A host
  whose store fails therefore drops the run at once: nothing the run
  says after that could be kept, and its window would never open again.
  - **The drop releases the held turns.** It releases every turn held for
    the host, unacknowledged. The agent is gone once what the run started
    has settled, and does not wait for acknowledgements that can no
    longer come.
  - **The host owns the failure.** It says which turn it could not keep
    and why. It ends its run as a host failure, even after an answer,
    which then stands but was not kept whole.
  - **A later resume starts from what was kept.** A host that keeps its
    transcripts durably resumes from the last turn it kept.
- **Parts are held as turns are,** for a parent whose start asked for
  them: each told part is held until the
  parent acknowledges it, counted with the turns against the window,
  and passed to the parent in the order told, interleaved with the
  turns, as `parent::Request::Part`. A parent keeps those told since the
  run's last whole turn it kept, and hands them back, with the activation
  each was told in, in its next start's parts.
- **Only the current window goes back.** Each told turn says whether it
  opens a window, so a host, or its store with the turns
  encoded, knows where the current window starts from that flag alone. Resuming a run,
  it sends the turns from the last that opens a window. Earlier windows'
  turns it may keep for people to read, and never sends.

## Credentials

- **Lent by the host:** an agent under a host gets each credential its
  endpoints need as a grant on the channel, or from the host's protocol
  layer in one process, named by account and generation,
  refreshed before it lapses; the agent's protocol layer
  holds it, and the domain names only the grant and the form its value
  takes. A grant's value is a credential, a bearer or a key, or a
  program source's name, and it decides
  the backend the run runs on. The
  host's domain knows each grant's form, the credential's scheme or the
  source's name, never the credential, so that a host in one process can
  refuse what it cannot run. A host lends as a key only a
  credential it never renews.
- **Renewals held:** a host whose grants come from elsewhere tells each
  run when it can renew none, and when it can again: its parent says so
  (`parent::Event::Renewals { held }`) and the kit sends `renewals` down
  each live run's channel. A
  worker's root says held at its link's loss and not held at the next
  hello; a host whose grants are its
  own never holds them.
- **Notices go up for the host to act on:** a credential unauthorized,
  an account limited, an account refused. The run that met one ends
  failed for its account, except an unauthorized bearer, which a
  refreshed grant may answer. An actual unauthorized response on a key
  ends its run at once unless a newer generation is already held. A host never moves
  a run to another account; which account its next run takes is the
  host's.
- **The local host's sources.** Each account the local host lends has
  the source its settings give it:
  - **its own sign-in** (`sign_in`): skein's OAuth driver with the
    registration of the provider's preset, a
    redirect on a port drawn for each sign-in unless the settings fix
    one, and the subject from the ID token. The record is kept
    privately in the credentials directory, under its lock, and read
    again before each refresh, so two processes never refresh one
    record twice. The access token is lent as a bearer, refreshed
    before it lapses; signing out revokes and removes the record;
  - **a key** (`key`): a key the person gave, kept privately in the
    credentials directory, lent as a key, never refreshed;
  - **the environment** (`env`): a named variable, for unattended use,
    lent as a key as it is and never refreshed;
  - **a program** (`program`): a program source, signed in by the
    program's own flow into its configuration directory. The host keeps nothing of the
    login: it checks the source's status, has the program's own sign-out run when the person asks, and lends the source's name;
  - **none** (`none`): for an endpoint that takes no credential, whose
    charter's LLM names no account. It
    lends no grant, and that LLM's calls carry no credential.

  Every other source lends its grants the same way, so the agent has
  one path for credentials. Another program's login is never read.

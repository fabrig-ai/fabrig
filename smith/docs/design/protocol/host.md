# Hosts

Provisional, 2026-10-07, revised 2026-10-20. The host's side of the
protocol:

- `smith-host-protocol`, the host's half of the channel, a component that
  any host owns;
- how a host makes the streams it runs on, spawning an agent or connecting
  to one;
- `smith-local-protocol`, the protocol layer of smith's own local host.

The contract is ../domain/host.md's.

## 1. In one page

- **The host's half is smith's.** A host owns `smith-host-protocol` as a
  component of its protocol layer (README.md, section 6). The half:
  - runs one channel per run, as the initiator, on streams it is given;
  - translates between the channel's records and `smith-host-domain`'s
    vocabulary;
  - fills grants' values in from the host's credentials, each in the
    form the channel names (channel.md, section 6);
  - checks a program source's login, and signs it out, when its host
    asks (section 2).
- **The streams are the host's to make:**
  - a spawned agent's pipes, from a contained tree (skein's `runtime/io/processes.md`, 2–4);
  - or a connection to a daemon.

  The half works the same on either.
- **The agent's tree is the run's containment.** The tree a host spawns the
  agent in holds everything the run starts, the agent's own trees
  included. The run is gone when that tree is proved empty
  (../domain/host.md, section 4).
- **The local host is a host like any other.** Its protocol layer adds:
  - a person at a terminal, or a prompt given once;
  - settings, which are the shell's;
  - transcripts in files;
  - signing in: to a provider, with a key, or through a program's own
    flow;
  - committing in place.

  Its agent runs inline, and a run whose account's source is a program
  runs on a spawned agent (section 5.6).

## 2. The host's half

- **Opening.** Once its streams exist, the half opens the channel with
  smith's magic, the one version it speaks and the credential, empty
  over pipes, and checks the agent's terms (channel.md, section 2). The
  run's start goes first after ready.
- **Translation.** The half decodes every record the agent sends and checks
  its order (channel.md, section 5), then hands `smith-host-domain` what it
  carries:
  - numbers, names, effects and deadlines, typed;
  - the turns, the result and the delivery's fields, decoded into the
    vocabulary's typed values, since the domain never parses
    (../domain/host.md, section 3);
  - a host tool's input, as the bytes the LLM wrote, for the host's own
    protocol layer to read.

  On the way down, it encodes the domain's start (its charter and
  transcript among it), messages, answers, acknowledgements, grants and
  cancel.
  Named live and Start-carried messages preserve `finish_requested` through
  both spawned and inline adapters. False is ordinary text; only the run's
  admission can apply a true bit (../domain/run-messages.md, section 1).
- **Reads are the domain's.** After the opening, the half reads the agent's
  channel only when `smith-host-domain` asks, one read at a time, and reads
  nothing ahead. Each read is answered once: by one record, one live piece
  or the channel's end. A read the domain holds back holds the agent back,
  as when a run goes past its window (channel.md, section 7;
  ../domain/host.md, section 6). Opening and send outcomes do not answer or
  withdraw a read. Cancel leaves an outstanding read in place. A ping or
  an unsupported-kind notice is the channel's own (skein's `net/channel.md`,
  section 6), and the half reads on for the same demand. An end that comes
  between reads is kept, and answers the next one, once.
- **Deadlines become durations** on the way down, and durations become
  deadlines on the host's clock on the way up.
- **Grants:** the domain names an account, a generation and the form of
  the value, a credential's scheme or a program source's name. The half
  fills in the value from its host's credentials as it encodes
  (channel.md, section 6), and refuses one whose form is not its grant's,
  so no domain of the host's holds a credential (../domain/host.md, section
  7).
- **Checking a program source.** Before running the program, the half
  inspects the programs directory and then its named source directory,
  opening without following links, stating ownership and mode, and
  closing each descriptor. A missing level answers not signed in without
  spawning or making anything. Each existing level must be a directory
  of the effective user's own with no group or other bits. Any other
  open, stat or close outcome fails as unreadable with detail; nothing
  is chmodded. The shell opens the programs directory's parent, following
  links there, so linked parents are accepted. Inspection shares the
  host's check deadline and answers deadline on expiry, after its file
  resources settle. Once both levels are private, the half runs the
  program's status in the source's environment, with that same
  deadline, and answers usable, with the email its answer names where it
  names one, not signed in, signed in otherwise
  (naming how) or failed (programs.md, section 3). It is no record of
  the channel's: a host asks when it chooses, before it places a run on
  the source, and the agent checks again at the run's start. The half
  finds the program and the source's configuration directory as the
  agent does (agent.md, section 4).
- **Reading a list.** When its host asks, with an endpoint, a credential's value
  and a deadline, the half runs the agent with `--list` in the environment it
  gives every agent, holding no credential (agent.md, 6.1), writes the ask to its
  standard input, reads the answer from its standard output, and answers it, or
  deadline on expiry, once the child has settled. It holds the value no longer
  than that. Like a check, it is no record of the channel's and takes no slot.
- **Reading a program's usage.** When its host asks, with a program
  source, the check's deadline and the host's wall time, by which the
  read places each reset's year (programs-claude-code.md, 1.11), the half inspects both directory
  levels as a check does, then runs the program's usage command in the
  source's environment (programs-claude-code.md, 1.11), and answers once the child
  has settled: its windows, at most 8, each as the channel's usage notice
  has one (channel.md, section 4); not signed in; spent; or failed,
  missing, deadline, unreadable or exited, with its detail. Like a
  check, it is no record of the channel's and takes no slot.
- **Signing out of a program source.** When its host asks, the half
  runs the program's own sign-out in the source's configuration
  directory and environment, with the host's deadline (programs.md,
  4.1), and answers signed out or failed, with the detail. It reads
  nothing the sign-out removes. A run live on the source ends as a login
  lost (programs-claude-code.md, 1.6).
- **The end.** The domain reads on after the answer, to the channel's end,
  so that what the agent said before it went is heard. The end answers one
  read, and the half reports it once.

## 3. Spawning an agent

When `smith-host-domain` asks for an agent process, the host's protocol
layer spawns a contained tree:

- **the program:** an agent process, `smith-agent` as smith ships it or a
  host's own build of `smith-agent-shell`, with its configuration
  (agent.md, section 4);
- **an environment** given whole, holding no credential, nor any of the
  variables a program's environment leaves out (programs.md, 4.2);
- **the view:** at least the workspace's directories, writable as the start
  says, the binary and its configuration, and, for a run on a program,
  the program and the source's configuration directory, writable, since
  the program keeps its session there (programs-claude-code.md, 1.8). The rest is
  the host's choice;
- **the pipes:** standard input and output for the channel, and standard
  error, whose tail the half keeps for the domain's report of how the agent
  ended (../domain/host.md, section 4);
- **room for the agent's own trees** inside its tree, so they are held,
  stopped and proved empty with it (skein's `runtime/io/processes.md`, 2–4).

The spawn's deadline covers the opening. A tree that does not start, or
whose channel does not reach ready in time, is reported as an agent that
could not be started, with standard error's tail as its detail. Its exit
goes up with it, where the agent made one before its tree was proved
empty, so that one that exited 75, its kernel refused for want of memory
(agent.md, 6), is told from the rest (../domain/host.md, section 4).

The domain's stops become the tree's three steps: the cancel goes down the
channel first, then the termination signal, then the kill. Gone means the
tree was proved empty and the channel was read to its end.
The half reports the tree reaped only after the channel's end has answered
a read: it closes standard output then, and io releases the child only
once its pipes are closed.

- **Exit evidence.** io's exit status goes up with the process's end,
  never dropped: `exit`, the code the agent exited with or the signal
  that ended it. The domain pairs it with the steps it took, as `forced`:
  none, terminated or killed. So an agent killed past its grace, one that
  crashed and one that exited cleanly are told apart (../domain/host.md,
  section 4).
- **No signal to an agent that answered** until its exit grace has
  passed: after its answer it closes what it owns and exits by itself
  (agent.md, section 6).

## 4. Connecting to an agent, later

A connected agent waits on the domain (README.md, section 11). This is
what its host's protocol layer would do:

- **a socket** to the daemon's address, with TLS when it is remote;
- **the credential** in the opening, which the daemon's configuration
  decides on;
- **keepalive:** pings while nothing is sent, and silence and stall
  deadlines, armed by the host's protocol layer from the channel's
  queries (skein's `net/channel.md`, section 9);
- **a lost connection** is a channel hung up while the run is live. What
  that means for the run waits on the domain (README.md, section 11).

## 5. The local host's protocol layer

`smith-local-protocol` is the protocol layer of `smith-local-domain`
(../domain/host.md, section 8).

### 5.1 The terminal

- **The person's words are messages.** A line the person enters is one
  message, and a line ending in a backslash continues it. The first line
  of a chat with no live run starts one, carried in its start; later
  lines go to the live run as they are entered (../domain/host.md, section
  8).
- **The run's words are shown** as its turns arrive: the LLM's text, each
  tool it calls by name, and how each ended.
- **Notices are typed.** The local domain says what to show as notices
  of a closed set of kinds (waiting, checking, a line not delivered, a
  failure, a warning, a sign-in step), and the terminal protocol renders
  each as whole lines, ending each with a newline. Worlds observe notices
  by kind, never by their bytes.
- **Failures are shown in words,** whichever kind of agent runs: one
  line saying what failed, from its typed failure, such as the budget
  naming what ran out, or the model with its provider's class and the
  limit that fired, then its bounded detail where there is one, such as a
  spawned agent's error output's tail. A refused start says what was
  refused, and an end with no detail still says how the agent ended. The
  same words go to the operator's error output for unattended use. No
  failure is shown as a fixed message or as a type's debug text, and none
  enters a turn or a prompt.
- **Lines not delivered** are shown by name after a cancel, a failure or
  a refusal, then dropped (../domain/host.md, section 8).
- **While the run waits,** having read every line sent to it, a prompt
  says so.
- **Interrupting:**
  - the first interrupt is the run's cancel;
  - a second, before the run has answered, drops the run (../domain/host.md,
    9.2), or, for a spawned agent, stops its tree.
- **Headless,** with no person at the terminal: the result goes to
  standard output and the human status to standard error, or, when
  asked, the event stream (events.md) goes to standard output instead
  (`../shell/README.md`).

### 5.2 Configuration

- **The local host's settings are the shell's** (`../shell/README.md`):
  TOML, strict and bounded, layered from built-in defaults through the
  user's file, the repository's `.smith/`, overrides and flags, with
  provider presets that supply endpoints and known models' declared
  values. They cover:
  - accounts, each with its provider and its source, and the account
    each endpoint runs on (`../shell/settings.md`, 1.2);
  - the credentials directory, and the programs' paths;
  - prices;
  - a budget;
  - models;
  - conventions;
  - a result contract, a report by default;
  - the commands' environment.
- **A workspace may override them** for itself. Where settings are kept,
  and in which format, is the binary's (`../../development/local-host.md`).
- **The local host puts the effective values in each run's charter,** so
  the domain enforces what the host chose. For a spawned agent it also
  writes the agent's configuration, as generated JSON (agent.md, section
  4).
- **Its graces are derived, not guessed:** a spawned agent's exit grace
  from the agent's teardown bound (section 5.6), as skein's `runtime/shell.md`,
  section 12 has a supervisor derive it.

### 5.3 Transcripts

Before the first durable Load reads `fresh` or `state`, it reads the bounded,
no-follow `format` file. Its generated `Layouts` record names the
`smith-local-store` family fingerprint, then `smith-transcript`'s. Both are
computed from the schema texts the build embeds,
`schema/local-store-v1.schema` and smith-transcript's `transcript-v8.schema`,
each time the marker is written or checked. State,
fresh metadata, the whole turn envelope and delivery records use the generated
local-store family version 1. A turn's body is transcript version 8; a chat
whose marker names version 7's transcript fingerprint is refused as an older
transcript layout and left as it is. Generated envelope decoding owns
one bounded body copy, included in the store scenario's measured total.
The intermediate body copies are released once their aggregate transcript
piece is built, before concrete transcript decoding.

A missing marker permits creation only after a complete bounded scan finds
an empty directory, or only regular `format.skein-<16 lowercase hex>`
interrupted-create temporaries (skein's runtime/io/files.md, 10). These are never removed.
Any other entry or incomplete scan refuses as unrecorded. Malformed,
truncated or wrong-version markers refuse as a store-layout mismatch; IO,
symlink, directory and size failures refuse without adopting the directory.
The marker read is capped at its fixed generated encoding bound; a complete
marker followed by extra bytes is a size failure before decoding.
The absence scan reserves the marker's own entry and name bytes, so an
admitted interrupted create remains within the next scan's bounds. Store
layout is compared before transcript layout. No refusal writes,
removes or renames a file in that Store.

Creation uses `Expect::Absent`; only durable `Stored` permits Loaded-empty.
A conflict never overwrites the winner. A matching marker permits existing
journal recovery. One checked bit is reset on selection; every save asserts
it. Repeated Loads of the owned checked root skip only this check. The
fresh journal never removes `format`. A uniquely created ephemeral root is
checked at creation and retains its empty Load and known-file cleanup,
without marker IO. Jig-held transcripts are outside this check.

- **Each chat** has a directory under smith's state directory
  (`../shell/README.md`).
- **One store, one chat at a time.** The chat store's root is the
  workspace's chats, under smith's state directory, and it holds one chat
  at a time, named by one path component within its bounds. It selects
  another only when idle, no activation live and no store work in
  flight: it forgets what it remembered of the old chat, then loads the
  other, making it, private, when `/new` starts it
  (`../shell/commands.md`, 1). An `--ephemeral` chat's store holds its
  one chat in its private directory, and selects no other.
- **Each turn** is a file of its own, numbered by its place in the
  conversation, and written durably: the file and its directory are
  flushed before the turn is acknowledged (channel.md, section 7).
- **A chat's transcript** is its turns' files, in order, from the last
  turn whose record had `opens_window` (channel.md, section 4;
  transcript.md, section 3), with the chat's run identity, given in every
  start (../domain/host.md, section 8). Earlier windows' files are kept for
  the person to read, and never sent back.
- **Answers the transcript lacks** are kept the same way, until a waking
  prompt has told the LLM of them and a turn has been kept after it.
- **A program's session** is the program's, in its source's
  configuration directory, found by the conversation's session id
  (programs-claude-code.md, 1.8). An `--ephemeral` chat's program session is never
  resumed by a later chat, and stays as the program keeps its sessions
  (programs.md, section 9).

### 5.4 Signing in

Each account's source is the one its settings give it (../domain/host.md,
section 7), and its records and keys are kept in the credentials
directory, each record under its lock (`../shell/credentials.md`
):

- **`sign_in`, smith's own,** with skein's OAuth client and its driver
  (skein's `oauth/accounts.md`), as a public client with the
  registration its provider's preset carries (`../shell/credentials.md`
  ). The authorization page's address is shown at the
  terminal, and the redirect comes back to a loopback listener bound to
  127.0.0.1, on a port drawn for each sign-in unless the settings fix
  one. A redirect registered as `localhost` is accepted, and compared
  exactly, by skein. The record's subject comes from its ID token. The
  record is kept in a file only the user may read; its access token is
  lent to the agent as a bearer grant, and refreshed before it lapses.
- **`key`,** kept by `smith login` in a file only the user may read, and
  lent as a key grant, never refreshed.
- **`env`, a named variable,** for unattended use: a key grant, read at
  start, never refreshed.
- **`program`,** the program's own sign-in, handed the terminal
  (programs.md, section 4). The host holds nothing of it: it checks the
  source's login at startup and before each run on it, signs it out
  when the person asks (section 2), and grants the source's name.
- **`none`,** for a provider that takes no credential. It lends no
  grant: the charter's LLMs on it name no account, so the start carries
  no grant for them and their calls carry no credential (charter.md,
  section 2; channel.md, section 6).
- **Another program's login is never read** (`../shell/credentials.md`
  ).

- **A credential's value goes nowhere else:** not into settings shown, a
  trace or an event.
- **At the end,** the local host cancels a sign-in still waiting for the
  person before it closes the OAuth driver, since a close lets work in
  progress finish (skein's `../foundation/programming-model.md`, section 5.2). A
  termination signal after the answer aborts the driver with every other
  component.

### 5.5 Delivering in place

The local host's charters grant `deliver` by its configuration and never
`save` (../domain/run-delivery.md, 1.5): a commit in place is already what a save
would keep. A save asked of it all the same, by a charter of another
writer's, is refused, saying that this host does not save.

- **In each writable repository that changed,** the local host commits the
  checked tree, running git as a contained tree of its own. git's own
  directory is writable there, since the host, not the agent, writes it.
- **The commit's message** comes from the result's fields: the subject from
  the field the configuration names, `title` by default, and the body from
  the rest, in order.
- **Nothing is pushed** unless the configuration says so.
- **A plain directory's files** are kept as they are, and delivered says so.
  Whether they changed, which the run's *nothing* needs (../domain/run-delivery.md,
  section 1.2), the host learns from a snapshot of the tree before the run,
  its paths and its files' digests, compared with the tree at delivery.
  The snapshot is bounded, in entries, a path's bytes and a file's bytes,
  so it holds in the host's memory. A tree it cannot hold whole, or read
  whole (past a bound, a node neither a file nor a directory, a read that
  failed), is *unknown*, and unknown counts as changed: it never refuses
  a start, never fails a delivery, and is never taken for unchanged.
- **A repository whose head moved** since the run started is a stale
  delivery.
- **Each commit names its delivery** in its message, by the call's name,
  and the host keeps its intent to deliver until the answer is kept. A
  delivery a crash interrupted is then found and answered when the host
  starts again.
- **An uncertain step is not a failure.** A git step whose effect is
  unknown (its deadline passed, its output overflowed, or the head could
  not be read after a commit) is settled as a crash would be: the host
  looks for the delivery's commit in the repository before answering, and
  never commits again on doubt.
  - Found: the directory is delivered, with that commit.
  - Absent, with the head unchanged: the step did nothing, and the
    delivery goes on or fails as usual.
  - Still unknown: the delivery fails with the reason *unknown*. The host
    keeps its intent, and the next start settles it and tells the run what
    landed (../domain/run-messages.md, section 1).

### 5.6 The agent

- **The inline agent, by default:** the local domain owns
  `smith-inline-agent` as its child, and `smith-local-service` composes
  it with the effects, routing its requests to `smith-protocol-llm` and
  `smith-protocol-machine` in its own protocol layer and lending the LLM
  component its credentials directly (../domain/host.md, section 9). Its
  facts and content are drained every pass into the event stream
  (events.md).
- **A spawned agent, as a capability:** `smith-host-domain` with
  `smith-host-protocol` and an agent process (section 3), as smith's
  libraries offer it to any host. The local host's composition takes an
  agent of either kind, so its worlds run both, and the shipped
  `smith-agent` binary is the real-process proof.
- **A run on a program is spawned:** the inline agent has no program
  backend (programs.md, section 2), so the product spawns `smith-agent`,
  with its generated configuration, for a run whose account's source is
  a program; every other run stays inline. Spawning every run, as a
  setting, waits on contained trees (../domain/host.md, section 12).
- **Grace.** A spawned agent's exit grace is derived from the agent's
  teardown bound, which io's close deadlines make (agent.md, section 6;
  skein's `runtime/shell.md`, section 12), with a margin above it; a setting
  below it is refused (limits.md, `grace-over-teardown`). The inline
  agent's cancel grace is a setting of its own, before a drop.

## 6. What the domains are owed, and what skein owes

- **`smith-host-domain` is owed:**
  - the channel's records as its own vocabulary;
  - its processes spawned, stopped and proved gone;
  - each process's exit status;
  - standard error's tail for its reports.
- **`smith-local-domain` is owed:**
  - the person's lines as messages;
  - its files loaded and stored atomically;
  - its sign-ins and sign-outs, each source's state, and a program
    source's check;
  - its commits, each answered in smith's terms;
  - its agent's failures and end, typed, with their evidence and detail,
    whichever kind of agent runs.
- **skein owes:**
  - the channel;
  - contained trees;
  - sockets and TLS;
  - its OAuth client, with `localhost` redirects, and its fake issuer;
  - the OAuth driver that signs in with a registration, refreshes,
    reads a kept record again before a refresh when its owner asks,
    keeps records, revokes and lends (skein's `oauth/accounts.md`);
  - a directory's lock and private files (skein's `runtime/io/files.md`);
  - append streams and durable whole-file replacement, for the event
    stream and the chat's files;
  - the fake checkout, for commits in worlds.

## 7. The world

- **The host's half** in the channel's protocol world (channel.md,
  section 10).
- **A program source,** against the fake program (programs.md, section
  8): the half's check answering usable, not signed in, signed in
  otherwise and failed, and its sign-out answering signed out and
  failed, each in the source's own directory and environment.
- **Spawning,** in a simulated world with the fake machine:
  - agents that start, fail to start, miss the opening's deadline, exit
    after their last word, and ignore the cancel;
  - each step of stopping;
  - exit evidence: an agent that exits with success, one that exits with
    failure, one that ignores the termination signal, and one that exits
    on it after its answer, each reported once with its `exit` and
    `forced`;
  - an answered agent that exits within its grace, never signalled;
  - standard error's tail in the report.
- **The local host,** as ../domain/host.md, section 10 tells its stories, now
  with its protocol layer:
  - lines at a scripted terminal, and notices observed by kind;
  - chats resumed from files across runs of the binary, after a
    compaction from the current window's files only;
  - a sign-in against skein's fake issuer, with smith's registration, a
    `localhost` redirect and a port drawn for it;
  - a record refreshed by one process while another waits on its lock,
    then lends the newer record without refreshing;
  - a key kept and lent with its scheme, and an account from the
    environment;
  - a program source checked at startup against the fake program, each
    answer shown in smith's words, and a run on it spawned
    (programs.md, section 8);
  - each notice, limited, refused and unauthorized, shown in smith's
    words;
  - commits made in the fake checkout;
  - an interrupt in the middle of a turn, and a second that drops the
    run;
  - each failure shown in its words, in neither a turn nor a prompt;
  - each with the inline agent, and with a spawned agent, resumes,
    replays and lines crossing the answer included.

## 9. Open questions

- **A richer terminal:** a full-screen view of a chat, and several chats at
  once.
- **MCP servers** in the local host's configuration, as its first host
  tools, once MCP is a tool source.
- **Pushing from the local host:** which remote, and what a push that
  fails means for the delivery.

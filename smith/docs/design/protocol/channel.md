# The channel

Provisional, 2026-10-07, revised 2026-11-12. The channel between a run and
its host is smith's application protocol on skein's framed channel
(skein's `net/channel.md`). This document covers:

- its opening;
- its kinds and their records;
- their order and the rules a peer can break;
- flow control;
- grants, facts and live content.

The records' codecs are in `smith-channel`. The agent's half is
`smith-protocol-channel`, and the host's half is `smith-host-protocol`
(README.md, section 5). The charter and the result are charter.md's, and
turns' bodies are transcript.md's. What the channel carries is the contract
of domain/host.md, section 2.

## 1. In one page

- **One channel per run,** on skein's framed channel. The host is the
  initiator, since it spawns or connects, and the agent responds.
- **Down, from the host:**
  - the start, with the messages that triggered the run, its identity
    and the host's ask for live content;
  - messages;
  - answers to calls;
  - acknowledgements of turns;
  - grants;
  - a cancel.
- **Up, from the run:**
  - admitted;
  - messages refused, typed;
  - calls and withdrawals;
  - turns;
  - waiting;
  - long operations;
  - notices about accounts: limited, refused and unauthorized;
  - facts;
  - live content, in pieces;
  - the answer, its last word, with the last message read.
- **The host's half decodes what its domain holds.** On the wire the
  charter, the result and turns' bodies are bytes in their own codecs.
  The host's half (`smith-host-protocol`) encodes the charter and the
  transcript into the start, and decodes the result and each turn's body
  into the vocabulary's typed values for the host's domain, which never
  parses (domain/host.md, section 3). Host tools' inputs, and the text of
  answers and messages, stay bytes: the host's own protocol layer reads a
  tool's input.
- **Calls carry their names** (domain/run.md, 5.2): the activation, the
  completion and the position. Each is answered once.
- **Credentials travel as grants.** A grant's value is a credential, a
  bearer or a key, or a program source's name (section 6). Values cross
  the channel and stop at each side's protocol layer, so each domain
  sees an account and a generation only.
- **Live content is not a fact.** What the run's main conversation
  streams before a turn commits (its text and a tool call's input, later its reasoning) crosses as pieces, only at the host's ask, with
  room to spare, and never holding the run back (sections 4 and 7). The facts stay
  content-free (section 8).
- **Durations, never times.** Each side turns a duration into a deadline on
  its own clock.
- **Flow control has three parts:**
  - turns are held until acknowledged, within a window the start sets;
  - facts and live content go only while the run is admitted and has not
    answered, and only with room to spare;
  - each half's queue is sized from its domain's limits.

## 2. Opening

- **The magic is `smth`.** Versions start at 1. Each version is one table
  of kinds, and the records of that version's schema. Each half speaks
  one version, its build's, and offers only that one: this channel is
  per-build (README.md, section 8).
  The current version is 14 (`channel-v14.schema`), which adds a
  turn's parts, `part` up and `part kept` down (section 4), the
  start's `tell_parts` and parts, a directory's `results` and the
  drain's grace (section 3), for a host that keeps a run's place
  across its restart (domain/turn-parts.md); version 13 added the
  agent's `signalled` (section 4); version 12 added a program's usage
  window (section 4); version 11 added a program that
  started without smith's tools to a run's failures, and version 8 a
  model failure's status to its report.
  Its version is frozen at 14, as every wire's is (temper's
  `draft/archive/layouts-both-ways.md`, 3, which the user approved on
  2026-11-18, in place of the owner's rule of 2026-11-12 that moved it
  with every change to its layout): a change is made in its current text
  alone, its `schema/` holds that text and no other, and no older text
  is kept. Host and agent are one build (below), so nothing converts it.
- **The host and agent stay on one build.** A consumer that spawns agents
  pins their program and configuration for its lifetime, and never
  adopts a previous host process's agents. In temper, the worker pins
  both at startup and every run spawns that copy over local standard
  input and output (`temper/docs/design/domain/worker/agent-processes.md`, section
  1). The engine talks to the worker on jig's channel, not this one:
  restarting the engine leaves the worker and its agents together;
  replacing the configured agent program cannot change a running
  worker's later spawns. So nothing converts this channel between
  builds (`temper/docs/design/draft/archive/redeploys.md`, 4.2 and
  4.4). A connected agent spanning builds needs a compatibility contract
  before that shape is supported (README.md, sections 4 and 11).
- **The credential** is empty over a spawned agent's pipes. A connected
  agent's is still open (README.md, section 11).
- **The agent accepts at once** over pipes. A daemon decides by its
  configuration (agent.md).
- **Required and optional kinds.** Each version names the kinds it
  requires each side to take, and any it leaves optional: a peer that
  does not take an optional kind leaves it out of its terms, and the
  writer, refused at its entrance, carries on without it. A new kind,
  required or optional, changes the channel's layout and not its
  version, which is frozen (README.md, section 8): a worker and its
  agents are one build (above), so they take the same kinds.
- **Terms.** Each side checks the other's terms for every required kind it
  may send, and refuses with *limits*, naming the kind, when one is missing
  or too small. The agent's sending bounds come from its configuration, and
  must fit within what its hosts take. A host with smaller limits than its
  agents' configuration then finds out at the first opening, not in the
  middle of a run.
- **smith's refusal reasons,** from the application's range (skein's
  `net/channel.md`, 5.1):
  - **rules:** the peer broke the channel's rules (section 5);
  - **busy:** a connected agent is serving another run;
  - **unauthorized:** a connected agent did not accept the credential.

## 3. Down, from the host

| Kind | Record | When |
|---|---|---|
| start | the start (below) | first, once |
| message | a name; the sender's label; the text; `finish_requested` | any time after the start, in order |
| answer | a call's name, and its answer (below) | once per call, also after a cancel |
| acknowledge | a turn's number: that turn and every one before it are kept durably | as the host keeps them |
| grant | an account; a generation; how long it is valid; its value (section 6) | when the host refreshes one |
| renewals | whether the host's renewals of grants are held | when its link to what grants them is lost, `held`, and when it is back, not held (section 6) |
| part kept | a part's number: that part and every one before it are kept durably | as the host keeps them, from version 14 |
| cancel | nothing | at most once |
| drain | the grace, an optional `duration` (from version 14) | at most once, and never after a cancel: without a grace the run stops at the end of its current turn (domain/run.md, section 9); with one, at its answer, the calls in flight cut after the grace (domain/turn-parts.md, section 4). Only a host whose start asked for parts gives a grace |

**The start** (../domain/run-start.md, 1.2):

- **the activation number,** new for every start of the run;
- **the run's identity,** if the host keeps one: 16 opaque bytes, the
  same in every start of the run, resumes included. Without one, the run
  mints its own (../domain/run-start.md, 1.2). It reaches providers as the
  conversations' affinity (llm.md);
- **the charter,** as bytes (charter.md);
- **the workspace,** if any: for each directory,
  - the name the LLM calls it;
  - where it sits on the agent's file system;
  - whether it may be written;
  - whether it is a git repository;
  - for a merge in progress, the files left in conflict: at most 1,024
    in a directory, each path at most 4,096 bytes, the schema's
    ceilings, so a host's merge of a few hundred conflicted paths starts
    whole; a run takes as many as its run limits' `conflicts` and
    `conflict_path_bytes` give (`limits.md`), which the host's own bounds
    on a checkout's conflicts must fit;
  - its checks' results directory, `results`, if the host names one:
    where it sits on the agent's file system, at most 4,096 bytes, kept
    by the host as long as the directory's tree (`domain/run-delivery.md`, 1.1);
    from version 14;
  - its hooks' times, `hooks`, if the host names them, a record of
    `deliver` and `finish`, each an optional time, `time` and `asked`,
    two `duration`s, `asked` past `time` where the host cut what the
    directory asked at its ceiling; `ceiling`, a `duration`, the host's
    ceiling on a hook's time; and `fault`, at most 1,024 bytes, a line
    saying why the directory's times can't be read, empty where they
    can (`domain/run-delivery.md`, 1.1). temper's worker reads them from
    the directory's `.temper/hooks/config.toml`
    (`temper/docs/design/protocol/hooks.md`, 4.1). A host and its agents are one
    build (section 2), so it moves no version;
- **the transcript,** if the run resumes: its turns' bytes, in order, as
  they were told, from the last turn whose record had `opens_window`
  (section 4; transcript.md, section 3). Earlier windows are never sent.
  It is one piece: each turn's bytes after their length, a `u32`, as the
  codec writes a field of bytes (skein's `data/codec/README.md`, section 3). The
  piece is bounded at the resume limit's bytes, and the agent counts its
  turns against the resume limit's turns as it splits it, so a window of
  many small turns travels as one of a few large ones does
  (limits-derivation.md, 1.6). A piece whose lengths do not end exactly at
  its end, or with a turn past the turn's bound, is a malformed or
  oversized transcript (domain/session.md, section 3);
- **`tell_parts`:** whether the run tells its turns' parts (section 4;
  domain/turn-parts.md, section 3), for a host that keeps them; from
  version 14;
- **the parts,** if the run resumes a turn a drain cut: those the host
  kept since the transcript's last turn, in the order told, across the
  activations that told them, one piece as the transcript is: each a
  `KeptPart` record after its length, a `u32`. A `KeptPart` is the
  activation it was told in, its `turn`, `thread`, `call` and `kind`, and
  its body's bytes, as the part record had them (section 4). The
  transcript's turns and the parts count together against the resume
  limit, in turns and bytes (`limits-derivation.md`, 1.6). A host sends main's
  parts, then each sub-agent's, all of one `call` or none, in call
  order, while they fit; where main's do not, it sends the window alone.
  The agent drops parts past the limit, or that do not decode, and
  resumes from the window alone, never refusing the start for them.
  From version 14;
- **the calls the transcript does not hold as answered,** that the host
  answered: a call whose turn was never told, or one the run withdrew and
  the host decided later. Each is a name, the tool, and the answer the
  host decided: a host tool's text, as a result or an error; a delivery's
  answer; or too large, when that answer is larger than the run takes.
  Busy, unavailable and withdrawn are not decisions, and never appear
  here. The run tells the LLM of them as text in its waking prompt, since
  they have no open place in the history to go back to (../domain/run-messages.md,
  section 1);
- **the messages** that triggered the run, if any: each a message record
  (a name, the sender's label, the text, `finish_requested`), in order, at
  most as many as the run's inbox holds, each within its message bound as it
  reads it (section 5); a start whose messages do not fit is invalid.
  They enter the inbox at admission, before any message sent after the
  start (domain/host.md, section 2). A headless host sends its prompt so;
  a host that starts a run before it has a message sends none;
- **the grants** the accounts of the charter's LLMs need (charter.md,
  section 2);
- **the ask,** if the host wants live content: one boolean for each
  kind of it, `text`, `reasoning` and `input` (section 4). An absent ask,
  or one with every kind false, asks for nothing, and nothing is sent.
  The agent sends `text` and `input` only: an ask for another kind is not
  refused, and gets nothing. The ask holds for every activation the start
  opens, and a resume's start makes its own;
- **the window:** how many turns, and how many bytes of them, may be
  unacknowledged (section 7). It must hold at least one turn of the largest
  size the agent may send, or the start is invalid. A host that keeps no
  turns gives a window it will never fill, and acknowledges each turn at
  once.

**An answer to a call** is one of:

- **for a host tool,** its text as a result or as an error (domain/run.md,
  5.2);
- **for a model,** the model's record, an `Llm` of smith's charter as
  bytes (charter.md, section 2), which the agent decodes with its
  configuration's endpoints as it decodes a charter's LLMs; or refused,
  with the host's words, at most 1,024 bytes (domain/run.md, 5.3). A
  record that does not decode is the run's refusal, naming the model.
  A host and its agents are one build (section 2), so it moves no
  version;
- **for a delivery or a save,** delivered, nothing, refused, failed or
  stale, with what each carries (../domain/run-delivery.md, 1.2 and 1.5), in the one
  delivery record, so a host that keeps a delivery's answer keeps a
  save's alike:
  - delivered names each directory and what was made of it;
  - refused names what the LLM can fix;
  - failed carries its reason, and the tail of the host's diagnostic
    output with the bytes dropped before it;
- **busy:** the host has no room to decide it now;
- **unavailable:** the host cannot say what became of it;
- **withdrawn:** the host settled a call the run withdrew, without giving
  its answer. Whatever the host did stands, and the run asks again under
  the same name to learn it (domain/run.md, 5.2);
- **unsent:** the host settled a call the run withdrew that never reached
  what decides it, so nothing was done, and the run asks again as after
  busy (domain/run.md, 5.2). `Reply`'s last variant, `unsent`;
- **too large:** the host's answer is larger than the run takes. The run
  tells the LLM so, as an error, and does not ask again, since the host
  would answer the same.

## 4. Up, from the run

| Kind | Record | When |
|---|---|---|
| admitted | nothing | once, when the start is admitted |
| message refused | a message's name; why: too large, the inbox full, a name in use, or the run ending | when the run does not take a message |
| call | a name; the tool; its effect; its deadline, as a duration; what it asks (below) | while the run lives, each name once while in flight |
| withdraw | a call's name | once per call, at most |
| turn | its number in this activation; the spend so far; the last message read, if any; `opens_window`; its body, as bytes (transcript.md) | numbered from one in each activation, each once |
| part | its number in this activation; its `turn`; its `thread`; its `call`; its `kind`, `answer`, `result` or `window`; its body, as a turn's bytes (transcript.md) (below) | only to a start that asked (`tell_parts`), numbered from one in each activation apart from turns, each once; from version 14 |
| waiting | the last message read, if any | when the run waits for a message, or awaits its first |
| long | what it is (`check`, `completion`, `command` or `grant`) and how long, at most, as a duration | when the checks, an LLM completion or a command start, a completion waits out its provider's rate limit (as `completion`, until its retry), or a completion waits for a grant (domain/session.md, section 4) |
| long done | nothing | when one ends |
| background | its number in this activation, from one; its description, if its call gave one (below) | when main starts a command that runs on beside its turns: a job, as its `shell` call answers `running` (domain/session.md, section 5); on a program backend, a background command, once its result is told (programs-claude-code.md, 1.12) |
| background ended | its number | when that command ends before the run answers: a job's process ended, its end read or not; a program's command ended (programs-claude-code.md, 1.12); never for one the run's end stops |
| unauthorized | an account and a generation | when a provider refused that credential, or a program source's login was lost (programs-claude-code.md, 1.6) |
| limited | an account, and its reset (below) | when its account reached a usage limit |
| refused | an account, and the provider's code and reason (below) | when its provider refused the account what the run asked, such as a model its plan does not serve |
| usage | an account, and one usage window (below) | at each `rate_limit_event` a program reports (programs-claude-code.md, 1.6) |
| fact | one fact (section 8) | while the run is admitted and has not answered, with room to spare; any other is not projected, and counted (section 7) |
| live | a piece of live content (below) | while the run is admitted and has not answered, only for a kind the start asked for, with room to spare; any other is dropped, and counted (section 7) |
| signalled | the signal, `interrupt` or `terminate`; the sender's process id, if the system names one | at most once per run: when the agent hears a termination signal while the run is live, its channel open and the host's cancel not yet heard, or at its admission for one heard before it; a request to the host, never a cancel (agent.md, section 6; domain/host.md, section 4); added in version 12 |
| answer | the turns it took; what it spent; the last message read, if any; how it ended (below); the descriptions of the background commands its end cut short (below) | the last word |

**A background command** is main's work that runs on while its turns
go on, a job or a program's background command, told so that a host can
show what its run waits on and what its end stopped (temper's request of
2026-12-05):

- **its description:** a program's command's `description`
  (programs-claude-code.md, 1.12), cut at a character to 256 bytes, so
  that a host names it in the agent's own words; none for a job, whose
  `shell` call has none, or a command whose call gave none, which a
  host words as a command the run started;
- **its number** names it for its end alone: a host keeps nothing of
  it past the run's answer;
- **cut short,** in the answer: the description of each background
  command told and not ended when the run answered, empty for one with
  none, whatever the end, in the order they started, at most 16, the
  rest left out. Parking closes
  main's session and ends the program, so a parked run's are stopped
  too (domain/run-messages.md, 1, *Parking*), as are those the wind-down
  parked over.

**A piece of live content** is what the run's main conversation's
completion streamed, in bytes, before its turn commits:

- **`turn`:** the number the turn being written will have in this
  activation, as the turn records number them (the last turn told, plus
  one);
- **`retry`:** the completion's retry within that turn, from 0. Each
  retry's content starts again at offset 0, and replaces the last
  one's;
- **`kind`:** `text`, `reasoning` or `input`;
- **`offset`:** the first byte's offset within that retry's stream of
  that kind, and for `input` within that call's input;
- **`bytes`:** the content, within the piece bound (limits-derivation.md,
  1.6);
- **the call,** for kind `input` only: the call's provider id and its
  tool's name, as the completion names them. Absent for the other
  kinds.

The schema carries all three kinds. Text and tool input are produced;
reasoning has no producer. A completion of a sub-agent or a compaction
gives none. Content is bytes: a piece may end inside a
character, and the host's owner joins the pieces before it decodes.

A call's first input piece comes at its start, as soon as the
completion names its id and tool and before any of its input: offset 0
and no bytes, so that the host knows the call is being written while
the model writes its input (temper's request of 2026-12-06: a large
input took 16 s to write, and nothing said so). A completion whose
provider names a call only with its first input bytes gives the first
piece with them. Each call's input pieces are contiguous within a retry; opening a later
call fences earlier calls' argument bytes. Text has its own stream.
Pieces of one stream of one retry follow in offset order, each starting
at or after the end of the one before. A start after the end is a gap,
the bytes between dropped (section 7); a reader marks a gap and carries
on. The pieces carry no count of what was dropped: the agent counts it
(section 7).

**A part** (domain/turn-parts.md, section 2), from version 14:

```
enum PartKind { answer, result, window }
record Part { number: u32 turn: u32 thread: u32 call: u32 kind: PartKind body: bytes 33554432 }
record PartKept { number: u32 }
record KeptPart { activation: u64 turn: u32 thread: u32 call: u32 kind: PartKind body: bytes 33554432 }
record Drain { grace: option duration }
```

- **`turn`:** the number main's turn in flight will have in this
  activation, the last turn told plus one, as a live piece's;
- **`thread`:** the conversation's, main's zero; **`call`:** for a
  sub-agent's part, the position of the `sub_agent` call it answers
  among main's answer's blocks, and zero for main's;
- **its body** is bounded as a turn's, and counts with the turns
  against the start's window of unacknowledged turns and bytes
  (section 7); a `part kept` acknowledges it as `acknowledge` does a
  turn.

**Long operations** are what the run waits on below it with deadlines of
its own, so the host's watchdog stretches over them (domain/host.md,
section 4). They may overlap: each long done ends one begun before it,
and the watchdog stays stretched while any is open, to the latest end
their spans allow.

**The last message read** is the run's fence: on a turn, on waiting, and
on the answer, where it is final. Every message sent and not covered by
the answer's fence went unread (domain/host.md, section 2). It is absent
while the run has read nothing: a run awaiting its first message waits
with no fence.

**`opens_window`** is true for a turn of kind window and for a
conversation's first turn, the two turns a transcript can start from
(transcript.md, section 3), and false for every other. A host, or its
store with the turns encoded, reads where the current window starts from
it alone: resuming a run, it sends back only the turns from the
last one with `opens_window` (domain/host.md, section 6).

**What a call asks:**

- **a host tool:** its name, and the input the LLM wrote, as bytes;
- **a model:** the name a `sub_agent` call's `llm` gave, at most 128
  bytes, as an LLM's `model` is (charter.md, section 2), asked only
  under a charter with `more` (domain/run.md, 5.3). Its effect is a
  read, and its deadline the longest of the charter's host tools', or
  one minute where it declares none;
- **a delivery:** the result's fields, each a name and text, which the host
  reads to do what delivering means to it;
- **a save:** nothing more: the host makes the tree durable as it would
  a delivery, with no fields, and marks it unchecked in its own terms
  (../domain/run-delivery.md, 1.5). The call's effect is a write.

**The account notices' fields:**

- **the account,** in each, the number its charter's LLM names it by
  (charter.md, section 2);
- **the reset,** in limited: how long until the account may be used
  again, an optional `duration`. It is absent when its provider did not
  say, and zero when it said zero (skein's `llm/vocabulary.md`, 1.5);
- **the code,** in refused: the provider's error code, else its error
  type, as text within its bound. It is empty when the provider gave
  none, or one past the bound, which is left out, never clipped (skein's
  `llm/vocabulary.md`, 1.5, and `llm/README.md`, 7);
- **the reason,** in refused: the failure's detail, the provider's text,
  within its bound, cut at a character's boundary.

The code and the reason are each text within its bound, which
limits.md, 2.4, gives.

**The usage window,** in usage, added in version 12 (`UsageWindow`): its
label, 1 to 32 printable ASCII bytes; its length, an optional
`duration`; its share used, optional basis points from 0 to 10,000; its
reset, the provider's optional wall time in Unix seconds, as given, never
a duration, so that two reports of one reset are equal; and its state,
`UsageState`: open, warned or limited. The channel is per-build, so
nothing converts it across builds (temper's `draft/archive/redeploys.md`, 4.4).

**How a run ended** (domain/run.md, section 9):

- **accepted,** with its result, as bytes (charter.md);
- **parked,** with what ran out where a part of its budget began the
  wind-down it parked in (domain/budget.md, 1), named as the budget's
  failure below names it, what ran out, what was used and its bound,
  else none, so that a host can say a run paused at its limit;
- **failed,** typed, so the host can act without reading prose:
  - the model, with its provider's failure class, its evidence, the
    charter's index of its model, its attempts and its report, the
    status a program reported among it (programs-claude-code.md, 1.6); a limited account,
    with the account and its reset as the limited notice has them
    (above), the reset measured when the run answers; a refused account,
    with the account and the provider's code as the refused notice has
    it; an unauthorized account, whose program source's login was lost;
    a program that started without smith's tools, `ModelFault::Untooled`,
    carrying a `ProgramFault` whose exit is none, naming it, with its
    detail (programs-claude-code.md, 1.6), added in version 11; or a program that
    could not run, naming it, with its detail (programs-claude-code.md, 1.6);
  - the budget, naming what ran out, with what was used and its bound;
  - policy;
  - cancelled;
  - stale;
  - a transcript it could not resume, saying which refusal
    (transcript.md, section 4);
- **refused at the entrance:** busy, or invalid, saying what, such as a
  start's messages beyond the run's bounds. A refused start is answered
  with no admitted before it, no turns and no spend, and its messages are
  refused with it.

The local service's live-text edge has four slots (`LIVE_SLOTS = 4`),
filled by the agent process. Text past them or for another run is dropped
and counted in `lost`; reasoning and input pieces are never kept. This
edge is independent of the channel's own flow control (section 7).

## 5. Order and rules

- **Down:**
  - the start comes first, once;
  - answers to calls come once per call, even after a cancel, since a
    delivery is never abandoned (domain/host.md, section 2);
  - the cancel comes at most once;
  - the drain comes at most once, and never after the cancel; a cancel may follow it; a drain with a grace only to a start that asked for parts;
  - a part kept names a part told, and never goes back.
- **Up:**
  - admitted, or a refused answer, comes first;
  - turns are consecutive from one, and their spend never falls;
  - parts come only to a start that asked, consecutive from one apart
    from turns; a part's `turn` is the last turn told plus one, and an
    answer of main's comes before any result of its turn;
  - a call's name is used once while it is in flight;
  - a message is refused at most once, and only before a fence covers it;
  - the last message read names a message the host sent, and never goes
    back across turns, waits and the answer;
  - a long done ends a long operation still open;
  - signalled comes at most once, after admitted and before the answer;
  - a piece comes only while the run is admitted and has not answered,
    only for a kind the start asked for and the agent sends, and its
    turn is the last one told plus one. Within a stream, a retry never
    goes back, a piece starts at or after the end of the one before it,
    and the bytes of a stream start at offset 0 in each retry;
  - **no piece follows its turn:** the pieces of a turn go up before that
    turn's record, and once the record is sent, no piece of that turn
    follows. The first piece of a retry starts at offset 0 unless the
    bytes before it were dropped, which is a gap from 0;
  - the answer is the last word, and its turn count is the turns told in
    this activation.

  A turn's number on the channel counts this activation's turns. Its place
  in the conversation, which goes on across activations, is in its body
  (transcript.md, section 2).
- **Who checks what.**
  - **Each half checks what its codecs and the order can show:** a record
    that does not decode, a kind out of order, a number out of sequence.
  - **The domains check the rest,** as domain/host.md, section 2 lists.
  - **The agent checks every message at ingress,** after rendering it as
    the run reads it (its label, a colon and a space, then its text)
    against the run's message bound, and checks its inbox's room and the
    name against those in use. One it cannot take is refused, typed, with
    a message refused record, and is never handed further, so nothing below
    ingress asserts on what a host sent (../domain/run-messages.md, section 1). The
    host's half and kit check with the same arithmetic first, and refuse
    at their own entrance with the same reasons (domain/host.md, section
    4), so a host that sends what its kit admits sees few refusals from
    the agent; those it sees are a message's terminal, not a broken rule.
  - **A charter that does not decode** is not a broken rule: the agent
    answers it as an invalid start.
- **A broken rule ends the channel.** The side that sees it refuses with
  *rules*. On the host's side, its domain hears of an agent failure.

## 6. Grants

- **Down as values:**
  - an account, the `u32` its charter's LLMs name it by (charter.md,
    section 2). It is a name, sparse, never an index;
  - a generation;
  - how long it is valid;
  - its value.
- **A value is one of,** told apart by a tag in the record, so no form
  is read as another:
  - **a credential:** its scheme, `bearer` or `key`, and its bytes,
    never empty. A key is a credential its host never renews; a bearer
    may be renewed by a later generation (domain/session.md, section 4).
    The dialect sends it as its provider takes that scheme
    (llm.md, section 7). It carries no account's id;
  - **a program source:** its name, 1 to 32 characters of `a-z`, `0-9`
    and `-`, which names its configuration directory in the agent's
    programs directory (agent.md, section 4; programs.md, section 3). It
    holds no secret, and a later generation changes nothing.
- **An LLM with no account has no grant.** Its charter names it no
  account, so the start carries no grant for it, and its calls carry no
  credential (charter.md, section 2; llm.md, section 7). No value stands
  for no credential: an empty one is a value the agent cannot install.
- **A value the agent cannot install:** one that does not read so, a
  scheme the endpoint's dialect does not take, or a program source for
  an endpoint that names no program. A start that carries one is
  refused, and a later grant of one fails as any credential the agent
  cannot install.
- **Renewals held.** A host whose grants come from elsewhere says when
  it can renew none, `renewals` held, and when it can again, not held;
  a run starts with them not held. While held, a completion whose
  renewable grant has lapsed waits for the next grant rather than
  failing (domain/session.md, section 4).
- **The agent's half keeps the values** in a table keyed by account,
  holding two generations of each, so a refresh does not cut a call in
  flight. It hands the domain only the account, the generation and when
  the grant lapses. The LLM component reads the value from the table
  when it starts a call (llm.md).
- **The host's half fills the values in** from its host's credentials,
  or with the program source's name, so the host's domain names only
  accounts, generations and each value's form: a credential's scheme or
  the source's name (domain/host.md, section 7). The half refuses a
  value whose form is not its grant's.
- **A value goes nowhere else:** not into a turn, a fact, a trace or a
  charter.

## 7. Flow control

- **An acknowledgement means durable.** The host acknowledges a turn once
  it would survive the host's own crash, since the agent then holds it no
  longer. A host that keeps turns less safely acknowledges at once, and
  does not resume from what it may have lost.
- **The window.** The agent's half counts turns, and their bytes, sent and
  not yet acknowledged. When the window is full, the run waits, without
  starting another completion, until an acknowledgement makes room
  (domain/host.md, section 6). A host also stops reading a run that goes
  past it. The host's watchdog is paused while the run waits for room.
- **Facts are projected, never held.** The agent's facts reach the
  channel as one of their sinks; the event stream is another, beside it,
  with its own policy (events.md; agent.md, section 5). The
  channel projects a fact only while the run is admitted and has not
  answered, and only while the queue's room leaves enough free for the
  window, the calls in flight, the notices, the long operations and the
  answer. Every other fact, before admitted, after the answer or without
  room, is dropped from the projection and counted as not projected; none
  holds the run back, and none is taken from the other sinks.
- **Live content is best effort,** as facts are: a piece goes up only
  while the queue's room leaves enough free for everything else, by the
  rule for facts, and none holds the run back. The agent coalesces what
  the completion streams into pieces by a byte bound and an interval,
  whichever comes first. Bytes with no room to go are held, up to a
  shared bound for the retry's text and calls; past it the newest are dropped, so what is held stays whole from
  its start, and the next piece to go starts past the dropped bytes: a
  gap (section 4). Unnamed arguments, arguments of an earlier call after
  a later call opens, and arguments whose identity is invalid (id over
  256 bytes, tool over 64, or either not UTF-8) are also dropped.
  Every dropped byte is counted, as live bytes not
  projected, beside the facts' count. The numbers are in
  limits-derivation.md, 1.6. When a turn's record is ready, the bytes still
  held for it are sent or dropped first, so no piece follows its turn
  (`channel.md`, section 5).
- **Each half's queue** is sized from its domain's limits:
  - **the agent's:** the window, the calls in flight, a refusal for each
    message in flight, the notices, the long operations open, the answer,
    and a reserve for facts and pieces;
  - **the host's:** the start, the messages in flight, the answers to the
    calls in flight, the acknowledgements, the grants and a cancel.

  So a domain that keeps its own bounds is never refused by its channel.
- **Progress.** Every record the host's half reads counts as progress for
  its watchdog. A connected agent's channel adds skein's keepalive, with
  silence and stall deadlines (host.md). Over pipes, the process's end is
  the channel's end.

## 8. Facts

A fact is content-free (domain/run.md, section 10): what happened, and
when, as a duration since the run's start. The time is taken when the
fact is emitted, never when it is projected, so a fact that waited in a
queue still says when it happened. The kinds the channel projects, for
liveness:

- a run admitted or ended;
- an LLM call started, retried or finished;
- a tool, or a check, started or finished;
- text arriving from the LLM, counted, never carried. The count is the
  fact's: the text itself crosses only as live content (section 4).

The run's other facts (domain/run.md, section 10) reach the event stream
only.

The local service measures received turns within the host's
unacknowledged-turn credit, its other edge filled by the agent process.
An over-credit turn is not measured, never gets a `SaveTurn`, and is
faulted by the domain. Its sent-message timestamps are filled by the
service's own sends, have no cap, and are released by read fences
(domain/host.md, section 2).

Content is not a fact. A trace with content is the event stream, a
separate sink of the same facts with content as its capture policy
allows, under its own delivery policy and its own count of loss
(events.md), and never crosses the channel. Content crosses the channel
only as live content, at the host's ask, in pieces that are never
facts: the run's domain never holds it (domain/run.md, section 10). Where
a trace is kept is the agent's configuration (agent.md).

## 9. What the domains are owed, and what skein owes

- **The domains are owed:**
  - **translation** of every record into their entities, and back, with
    small total functions: `smith-domain` on the agent's side and
    `smith-host-domain` on the host's;
  - **durations** turned into deadlines on their own clocks;
  - **grants** reduced to names.
- **skein owes:**
  - the framed channel (skein's `net/channel.md`);
  - codecs generated from `smith-channel`'s schema (skein's `data/codec/README.md`);
  - streams: pipes and sockets from io, and TLS.

## 10. The world

- **The codecs:**
  - records-only drift, under skein's
    `data/codec/golden.md`, section 1; fixed-rule values built from
    embedded current text, with no generated test targets;
  - each decoder fuzzed in the fuzzy suite.
- **A protocol world:** the agent's half with `smith-domain`, under a
  scripted LLM and machine, against the host's half with
  `smith-host-domain`, under a scripted host. Both are joined over a pipe
  each way, and over a socket-like stream.
- **Its stories:**
  - a run from start to answer;
  - a start carrying messages, which the run opens on, and a start whose
    messages exceed the run's inbox, refused as invalid;
  - the run's identity kept across a park and a resume;
  - messages that cross the answer, its fence naming the last one read
    and the rest unread;
  - a message one byte over the run's bound as the run reads it, one
    beyond its inbox and one under a name in use, sent past the host's
    own checks, each refused typed, with nothing below ingress failing;
  - an LLM completion and a command that outlast the no-progress
    deadline, each reported as a long operation, and the run not stopped;
  - a run resumed from a transcript, with calls answered that the
    transcript does not hold as answered;
  - a run compacted, parked and resumed, the host sending back only the
    turns from the last with `opens_window`;
  - a run awaiting its first message, its waiting record with no fence;
  - a run parked, resumed and parked again, its turns numbered from one on
    the channel each time and without a gap in the conversation;
  - a host tool answered as the agent loses its channel, before
    the turn is told;
  - host tools answered busy and asked again under their names;
  - a delivery, and one found stale;
  - a cancel in the middle of a turn;
  - a full window holding turns back until acknowledged;
  - a window that holds one turn of the largest size, and one too small,
    refused;
  - a peer that leaves an optional kind out of its terms;
  - grants refreshed while a call is in flight;
  - a grant of each form: a bearer, a key, a program source's name,
    each installed; one of each kind the
    agent cannot install, refused;
  - each notice: unauthorized, limited with a reset and without one, and
    refused, and a failed run naming its limited or refused account;
  - a limited notice with a zero reset, and one with none, each read as
    sent;
  - a refused notice whose provider's code is past its bound, sent
    empty, and whose reason is past its bound, cut at a character's
    boundary;
  - an LLM with no account: its start carries no grant, and its calls
    run with no credential;
  - facts dropped under pressure, and facts after the answer, each
    counted as not projected while the event stream keeps them all;
  - a start asking for text: a completion's pieces arrive in order with
    their turn, retry and offset, before that turn's record, and the
    joined bytes equal the text the turn tells;
  - a start with no ask, and one asking for reasoning only:
    no piece, and the facts as before;
  - input asked: three sub-agent calls and finish each start at offset 0,
    with distinct ids and scripted arguments, and children give no piece;
  - a retried completion: the second try's pieces start again at offset
    0, and a reader keeps only that try's;
  - a channel with no room: pieces held, then dropped past the held
    bound, a gap in the offsets, the drop counted, and the turn's record
    still sent with nothing behind it;
  - the main conversation only: a sub-agent's and a compaction's
    completions give no piece;
  - no version in common, a version-1 peer among them;
  - a host's terms too small, refused at the opening;
  - an agent that exits after its last word, still read to the end.
- **Its referee:**
  - what one domain sent, the other received;
  - one answer per run;
  - every message ends once: read by a fence, refused, or unread after
    the answer's fence;
  - every call answered once;
  - turns in order;
  - no piece after its turn's record, and no piece before the admitted
    or after the answer;
  - pieces of a kind the start did not ask for: none;
  - no credential's value in a turn, a fact, a piece or a domain.

## 12. Open questions

- **A transcript in pieces,** if a start's frame proves too large to hold
  whole on either side.
- **A connected agent's credential** (README.md, section 11).
- **Which facts cross:** whether a host wants more than liveness from them,
  such as a call's model or a tool's name. Content is answered: it crosses
  as live content (section 4), never as a fact.
- **Reasoning as it streams:** the schema carries its kind (section 4);
  whether to produce it, asking each provider for readable reasoning.

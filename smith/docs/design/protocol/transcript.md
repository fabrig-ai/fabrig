Contract: the stored form of turns and transcripts, `smith-transcript`; hosts that keep turns, the agents that resume from them, and readers that show them depend on it.

# Turns and transcripts

The records of a
conversation kept beyond its process: a turn, as a run tells it, and a
transcript, as a run resumes from it. They
are the family `smith-transcript`, versioned on their own, since a host
keeps them as long as it likes and a later agent reads them
([versions.md](versions.md)). The schema is
`smith/crates/smith-transcript/schema/transcript-v8.schema`; this document
keeps what it can't say.

## In one page

- **A turn is one completion:**
  - the messages around it, in order;
  - the provider's blocks, in position;
  - its calls, as the LLM wrote them;
  - their results;
  - what it used and cost.

  A window turn is a compaction's: its messages are the new window's
  opening.
- **A transcript is the current window's turns, in order:** from the
  conversation's first turn, or from its last window turn. A host keeps
  each turn's bytes as it was told and sends back, in order, those from
  the last turn whose `opens_window` is true to resume. It needs no codec
  of smith's to do so: the channel's turn record carries `opens_window`
  beside the body (channel.md).
- **The affinity, the account and the backend are kept once,** in the
  transcript's opening turn, so a resumed conversation keeps its
  affinity, and a resume knows whether its window ran as its charter
  now asks.
- **A window is carried over, not refused,** when it ran on another
  endpoint, dialect, account or backend: it is compacted on the
  charter's LLM, and a new window opens there. Whether a
  host offers one from another endpoint or backend at all is the
  host's decision.
- **Usage counts are optional.** A count the provider did not report is
  absent, not zero.
- **Opaque provider blocks travel verbatim,** tagged with the dialect that
  wrote them, and go back only to the same endpoint and dialect. A
  window carried over sends none of them, and a program backend's turns
  hold none (programs-claude-code.md).
- **Results are kept as the domain holds them.** Text that the domain wrote
  is kept as text. A workspace tool's outcome is kept typed, and rendered
  for the LLM again when the conversation resumes.
- **Names resolved.** A turn means the same outside the session that made
  it: no ticket and no slot number, only the run's call names and the
  provider's ids.
- **Readers beyond the agent:** a host that shows turns, such as temper's
  web, decodes them with `smith-transcript` and renders them as it likes.

## A turn

A versioned record. Every turn starts with its version.

- **kind:** ordinary, or window, a compaction that opened a new window;
- **endpoint:** the name of the endpoint it ran on, as the agent's
  configuration names it, and the dialect of its provider, by its number (agent.md); for a window turn, those of the window
  it opens, as with its model;
- **model and effort:** for an ordinary turn, the model its completion
  was made with and the effort it asked for, if any; for a window turn,
  the model and effort of the window it opens, the charter's, whatever
  model and effort its compaction ran with. So the last turn always
  names the window's model, which a resume compares with its charter's. The compaction's own model, usage and cost
  are its conversation's records in the event stream (events.md), and the window turn's usage and spend stay the compaction's;
- **its place in the conversation:** from one, going on across the
  activations that resume it and across windows. The channel numbers turns
  per activation (channel.md);
- **affinity,** in an opening turn only: the run tree's
  identity, sixteen opaque bytes, and the conversation's thread, an
  ordinal, main's being zero;
- **account and backend,** in an opening turn only: the
  account the window's completions are paid by, as its charter's LLM
  names it, or none (charter.md), and the backend they run on, direct
  or a program, named as the agent's configuration names it,
  `claude_code` (programs.md). For a window turn they are the window's
  it opens;
- **system:** the exact supplied system text on an opening turn, bounded
  as text and absent on ordinary turns. The retained copy counts toward
  turn ownership and channel credit; it is separate from replay messages.
  A missing value means unavailable context, never reconstructed text;
- **context reference:** optional tokens for displaying an ordinary turn's
  usage, taken from its charter model alongside that usage (charter.md).
  A recovered answer keeps its original reference; window turns and older
  archives may have none. It is not a provider limit.
- **usage:** the tokens the provider counted, each optional and absent
  when not reported: input, output, cache reads, cache writes and
  reasoning tokens;
- **spend:** the run's spend so far, in the host's unit, sub-agents included;
- **jobs:** the highest job number the conversation has given so far,
  zero before its first;
- **messages,** oldest first, each from the user or the assistant, each a
  list of blocks:
  - **text,** with the provider's replay, if any;
  - **a refusal,** with the provider's replay, if any;
  - **a call:** the provider's id for it, the tool's name, and its input as
    the LLM wrote it, with the provider's replay, if any;
  - **a cut call:** the provider's id for it, the tool's name, and how many
    bytes of input it had when the completion reached its output limit.
    Its input is not kept, and its result is invalid with the problem *cut
    off*;
  - **an oversized call:** the provider's id for it, the tool's name, and
    the size of the input skein counted and never held. Its result is
    invalid with the problem *too large*;
  - **a result:** the call's id, and one of:
    - a workspace tool's outcome, typed (the tools' vocabulary: lines read,
      entries listed, an edit made, a file or empty directory removed,
      a directory refused as not empty, a command's exit and output, a
      command answered `running` with its job's number and its output so
      far, a job's output since its last answer with its end or
      `running`, and a command or a `job` wait a
      drain cut midway, `interrupted`: how long it ran, in
      milliseconds, absent when not known, and its output read before
      the cut as `running` keeps it, its head, its last bytes and the
      bytes dropped between; the same
      outcome, its time absent and its output empty, is a command's
      start, told as it starts so that a crash leaves it interrupted);
    - text the domain wrote, as a result or an error: a served tool's, or a
      host tool's answer;
    - invalid, with the problem found in the call;
    - not run, with why: outside the tool choice, naming the calls that
      were allowed; a completion's calls
      after its session ended; a compaction's; or a write or a command
      after a write of its completion that failed, naming that call by
      its position among the completion's calls, from 1, whose tool is
      that call's in the same message. A resumed history
      renders it as it rendered when told, so the prefix stays stable;
    - withdrawn;
  - **an opaque block:** the provider's bytes, tagged with its dialect's
    number (agent.md).

The working completion and history keep Responses replay with empty
summary lists. Display replay belongs only to that completion's pending
whole turn. Keep it from spare workspace and drop it rather than reducing
room for ordinary history, outcomes, copying, or handoff. When the whole
turn is published, it may substitute its alternate replay where the same
record and carrier still fit. Earlier answer and result parts, compaction,
and later requests never carry the display attachment.

A call's typed form is not kept. The agent decodes the input again when it
resumes, as it did when the call was made.

A turn's part, an answer or a result told as it comes to a host that
asks, is this record too, holding the
messages that part holds, and never enters a transcript: what it is,
its thread and its call ride beside its bytes (channel.md).

A window turn's messages are one user message holding text blocks, in
this order: the conversation's task, the summary preamble and the
summary, each a block of its own, and the messages held back for the
new window. It holds no call. Its usage and spend are
the compaction's.

## A transcript

- **Its turns, in order,** each as its own bytes, from its opening turn:
  the conversation's first turn, or its last window turn. They must share a
  version, an endpoint and a dialect, and be numbered without a gap from
  the opening turn's place. The account and the backend are the opening
  turn's for every turn after it.
- **`opens_window`** is true of a turn that can open a transcript: one
  of kind window, and the conversation's first turn, at place one. A
  told turn carries it, on the channel's turn record and in the run's
  vocabulary to a host in one process, so a
  host finds the current window without decoding a turn. A host resuming
  a run sends back only the turns from the last one with `opens_window`.
- **The opening turn carries the affinity, the account and the
  backend,** and no other turn does. Every window turn opens a
  transcript, and so carries them too.
- **Earlier windows are not part of it.** A host may keep their turns for
  people to read, but never sends them back. Once a window turn is told,
  the transcript the next resume needs starts there.
- **Answers the transcript lacks** are not part of it. A call whose turn
  was never told, or one the run withdrew and its host decided later, has
  no open place in the history. The start carries the host's answers to
  them beside the transcript, and the run tells the LLM of them as text in
  its waking prompt (channel.md).

What a host keeps is therefore the turns' bytes, and nothing it must
assemble.

## Resuming

A Responses reasoning item's display list can be kept in the archive's
opaque replay. It is not working history. A resume sender reads a copy
with these lists cleared before fitting the window and its carried
parts. The transcript protocol owns the bounded copy operation: it
preserves the versioned turn and all other replay, and never rewrites
the stored turn. An unreadable envelope is not treated as a size saving.
Archive withholding is a separate, fail-closed read rule.

The codec checks what a schema can:

- bounds;
- tags;
- text;
- one version, endpoint and dialect across the turns;
- numbers without a gap;
- an affinity, an account and a backend on the first turn and on no
  other;
- a first turn that is a window turn or at place one, and no window turn
  after it.

The session checks the rest before a completion starts:

- calls and results paired by their ids;
- no unresolved ticket;
- room for the waking prompt and a completion within its byte limits. A
  history that has that room but fails the window check is compacted
  before its first ordinary completion.

**A window carried over.** A transcript whose window ran on another
endpoint or dialect than its charter's main LLM, one the agent's
configuration does not name, another account or another backend, or
on a program whose session its host does not hold (programs-claude-code.md),
is not refused. The session compacts it on the charter's LLM before its
first ordinary completion, sending its history without opaque blocks or
provider's replay, which go back only to the dialect that wrote them,
and opens the new window there; its window turn records the new
endpoint, dialect, account and backend. A
message that history leaves with no block keeps a fixed text block in
its place. A host may instead start the run
fresh rather than offer a window from another endpoint or backend, and
jig's engine does.

Each refusal is distinct, and the run fails as transient, saying which:

- another version;
- malformed;
- unresolved;
- too large.

**No job is resumed.** A job does not survive its activation: a
`running` result renders as it was told, and a later `job` call naming
its job is answered as an invalid call. Its
number is not reused: the resumed session's next job takes the number
after the highest its last turn records, which counts the
jobs of every earlier window and activation.

## Rendering

- **A workspace tool's outcome is rendered by the LLM component**
  (`smith-protocol-llm`), live and on resume alike. Another release may
  render an old outcome in other words; what the LLM learns from it is the
  same.
- **Text the domain wrote** goes back to the LLM as it was written, so a
  served tool's and a host tool's results read the same after a resume.
- **A cut or oversized call** goes back to the provider as a call with an
  empty input, answered by its error, so the history stays replayable.
- **The affinity is not text.** The session puts it into every prompt, and
  skein's dialect renders it.
- **For people,** a host renders turns itself. smith offers the decoded
  records, not a presentation.

## Versions

- **Version 8 is current** (`transcript-v8.schema`). Its `interrupted`
  outcome is the one value that a plan to version 7's layout refuses. The local host records its layout in each chat's
  `format` (host.md), so a local chat whose layout differs is
  refused as an older store.
- **A resuming reader reads one version,** the current, like every format. Any other is the transcript refusal *another
  version*, and nothing is translated: its host starts the run afresh
  from its brief. A transcript of an older
  version is refused the same way, and is never carried over to another
  endpoint.
- **An archival client also reads version 6** by preserving its fields and
  marking its missing system context absent. It never reconstructs the
  supplied instructions or brief. This is a read adapter, not resumable
  history.
- **A host may keep turns of several versions** for people to read. A
  reader is handed a transcript in one version, and only one in the
  current version resumes.
- **A host that keeps turns converts them** to the
  current layout as it reads them, by plans from the texts it keeps, so
  its agent and its people read the current layout alone (Kept, and
  converted, below).

## Limits

- **A turn** is bounded by the bytes a session may hold, within the schema's ceilings.
- **A message's blocks** are bounded by a number derived from the declared
  calls per response (limits.md). It is never below the
  completion's block bound, and leaves room for the text a message holds
  beside calls or results: the messages appended after results, and a
  window's opening.
  The schema's ceiling is the vocabulary's, and the derived bound is
  within it. A configuration that breaks either relationship is refused at
  startup, naming it, so every completion a session accepts can be told.
- **A search's hits** are one piece within an outcome, since they share
  one bound: at most `search_hits` hits within `search_bytes`, any one of
  which may hold nearly all of them (limits.md).
  The piece holds each hit as the codec encodes a hit record, in order.
  The agent decodes them one by one, counting them against its
  `search_hits`, and refuses as malformed a piece whose hits do not end
  at its end. The hits stay typed; only their count and total are the
  piece's.
- **A transcript** is bounded by the resume limit, which is the host's and
  the agent's configuration's: the turns and bytes the agent takes in a
  start. Since a transcript holds one window, the resume limit is at least
  the most a session holds in a window (limits.md), so every
  transcript a live session leaves can be resumed, however long its
  conversation.
- **Generated bounds** describe one value: `encoded_bound` bounds its
  wire encoding, and `decoded_bound` its decoded ownership. Neither is
  a process heap sum.
- **A host that keeps turns** bounds what it keeps unacknowledged with the
  channel's window (channel.md).

## Kept, and converted

A host keeps turns beyond a release: jig's store keeps each in its
transcript's frames and reads them back after its engine is upgraded. That
host keeps each turn at the layout it was written at and converts it to
the current one as it reads it, by plans from the texts its registry
holds, so a run resumes across a change of turns and people read old
turns in the current layout; on the wire, jig's engine converts turns
by plans too. Every
other reader reads one layout, its own (Versions, above), and its host hands it no
other.

- **The kept families** are the turn's and the local host's store's:
  - **the turn,** `smith-transcript`, its records `Turn`, each a
    transcript's turn as its own bytes, its version first:
    the set below, which a host's store takes;
  - **the local host's store,** `smith-local-store`
    (`smith-local-protocol`'s `local-store-v1.schema`: its state, its
    turns and its deliveries), read after an upgrade by smith's local
    host alone (host.md). It is kept like the turn,
    under an owner of its own, `smith-local`; its
    `Turn.body` says `holds smith-transcript Turn`, so a turn it
    keeps moves by the turn's own layout. No other host takes it.

  Nothing else of smith's is kept for a later release's reader:
  - **results:** a tool's outcome is part of its turn, kept and converted
    with it. A run's result is its charter's (charter.md),
    which its host translates into its own records (temper into jig's
    tasks' results) and never keeps as smith's bytes;
  - **the event stream** is read as it is written (events.md), and is no host's store;
  - **the channel's records** a host keeps as bytes are `smith-pieces`,
    a wire of its own ([versions.md](versions.md)).
- **The words owed:** a turn's one field
  whose bytes are pieces says so, `hits: bytes 2097152 pieces Hit` in
  `Found`; the
  word moves the family's layout, no byte and no Rust. The local host
  records that layout in each chat's `format` (host.md),
  so a local chat made before the word is refused as an older store,
  Every other
  `bytes` of a turn is opaque: a provider's replay and opaque blocks, a
  call's input, paths, a command's output and a hit's text. A host's own
  schema says it holds the turn: jig's `transcript: bytes 33554432 holds
  smith-transcript Turn`.
- **The set, as data:** `smith-transcript` exports, as `&'static`
  constants, what a host's store takes, naming no host:
  - `OWNER`, `"smith"`, the owner its store set names; `FAMILY`,
    `"smith-transcript"`, as its texts spell it; and `ROOT`, `"Turn"`,
    the declaration a kept turn is;
  - `SCHEMA`, its current text, at 8, the one text it keeps: a store
    reads turns written at an older layout by the texts its registry
    holds, and no wire keeps one.

  jig's store takes the constants into its `Smith` slot, handed by the
  host's shell.
- **Frozen version.** `smith-transcript`'s version is frozen at 8, its
  layout its text's fingerprint: a variant appended, a bound widened or a
  declaration added is made in the current text alone and moves no
  version, and a change no plan derives needs smith's written
  converter, which the engine calls on the wire and a written job in
  the store. Version 6 remains available to
  archival readers without system context (Versions, above).

Contract: what each record of jig's worker channel means, how it is named, ordered, retained and sent again, and how credential grants cross it; every engine and worker build, of this and other versions, reads it.

# The channel's records

The bytes are the schema's,
[`worker-wire-v22.schema`](../../../../crates/jig-protocol-worker-wire/schema/worker-wire-v22.schema),
with each record's fields, bounds and defaults; the kinds and their
numbers are [`wires.md`](wires.md)'s, and what crosses between layouts
is [`layouts.md`](layouts.md)'s. This document holds what the schema
cannot say. In the tables, a **call** is answered once, an **answer** is
that one answer, and a **notice** is not answered. *Where the worker's
layout has it* and *where the engine's terms list it* mean the kind is
sent only to, or by, a side whose layout has it (`layouts.md`).

## Up, worker to engine

| Record | What it carries | Shape |
|---|---|---|
| hello | slots; the stop bound (below); the agent's bounds: for each endpoint it serves, its number, the largest window a charter may name on it and the largest output it runs a model at; the endpoint numbers that serve programs; the most turns, spend, time and waiting a run may have; its checks' timeout; the largest message a run takes and how many its inbox holds; the turns it keeps unacknowledged; the longest host answer its agent takes, in bytes, if it names one; the job kinds it runs, ascending and each once, each with the most bytes a spec and a result may hold and its longest deadline; workstreams held; the runs and jobs hosted, each with its task, attempt and phase, an answer waiting for acknowledgement as `answered`; `fresh`, whether no hello of the worker's process has yet been admitted; `application`, the application's bytes, what its worker's root reports of itself, read by no component of jig's, empty where it has nothing | first, once per channel |
| turn | task, attempt; its number within the attempt; its cumulative spend; the last message it read, by name, if any; the messages refused since the run's previous turn, each by name with smith's reason; whether it opens a window; its bytes, smith's turn | notice, kept by the hub until acknowledged |
| part | task, attempt; its number within the attempt, apart from turns; the turn it belongs to; its thread and its call, numbers smith gives; its kind; its bytes, smith's turn (Parts, below) | notice, kept until acknowledged; where the engine's terms list it |
| call | task, attempt; the run's name for the call, as bytes (Names); the host tool's name; whether it writes; its input; the time left on its deadline; `contract`, the version of the host's tools contract its run's charter names, with no default | call, answered by `relayed` |
| answer | task, attempt; the turns it took; what it spent; the unread fence, the last message it read, if any; the messages refused since the run's last turn, as a turn carries them; how it ended: refused (busy, invalid and what, or a version mismatch, `wires.md`), ended with its result, smith's bytes, parked, or failed with its typed failure and bounded detail and, for a failure of its model, the model call: endpoint, model, kind, evidence, HTTP status if one came, and the name of its refusal's cause if it was refused before it was sent; `bound`, the bound that ran out for a run parked or failed in the wind-down it began, else none; `cut`, the description of each background command its end cut short, in the order they started; what it left on resources and what it saved, the application's bytes | answer to an assignment, kept until acknowledged; a refusal kept by nothing (below) |
| guides | task, attempt; the application's bytes, its report of what the run was told from | notice, sent just before its attempt's answer wherever that answer is sent, kept and acknowledged with it; where the engine's terms list it |
| job answer | task, attempt; how it ended: refused (busy, or invalid and what), finished with its result, the application's bytes, or failed with its typed failure and bounded detail; what it left on resources | answer to a job, kept until acknowledged, sent once all its output is kept; a refusal kept by nothing |
| output | task, attempt; its number within the attempt, apart from turns and parts; its process's number; its offset in the process's output; a begin, a chunk, a gap or an end (Output, below) | notice, kept until acknowledged; where the engine's terms list it |
| fact | task, attempt; its value: the run's phase; a long operation begun (checks, an LLM completion or a command, with its span) or ended; a count from smith's channel facts (its kind, its time since the activation's start, its count); a piece of live content (its turn, retry, kind, offset and bytes) when the assignment asked; or a background command of the run's main begun, with its number and its description if its call gave one, or ended, with its number | notice, best effort |
| limited | task, attempt; the LLM grant's source number, `account`; how long until it may be used again, only where its provider said: absent stays absent, and an explicit zero is a supplied reset | notice |
| account refused | task, attempt; `account`; its provider's code and reason, as text | notice |
| unauthorized | task, attempt; `account`; the generation its provider refused, or whose program login was lost | notice |
| usage | task, attempt; `account`; one usage window (below) | notice |
| logins | for each program source the engine named, its name and its login's state on this host: usable, not signed in, signed in otherwise and how, or failed with bounded detail; for a usable one, the email its status names, where it names one | notice: once checked after each `sources`, then on each change and each `check` |
| signed out | a program source's name; whether the program's sign-out ran, or failed with bounded detail | answer to a sign out |
| list read | a read's number; the account's model rows (a name, an optional shown name, an optional window, an optional output, its efforts), or a typed failure: refused with a status, unreachable, unreadable, deadline or the agent's fault | answer to a read list, best effort: a number the engine no longer holds is dropped |
| usage read | a read's number; its usage windows, or not signed in, spent, or failed with the source's failure and bounded detail | answer to a read usage, best effort as a list read's |
| draining | nothing: the worker has started to shut down, and the fleet places nothing more on this channel | notice: once as its shutdown begins, before anything its cancelled runs send, and again after each hello while it shuts down |
| ask | task, attempt; the ask's number, the hub's for that attempt; the application's bytes | call, answered by `asked` |
| model | task, attempt; the run's name for the call, as a call's; a model's name a sub-agent asks for that its charter doesn't list | call, answered by `model given`; where the engine's terms list it |
| paused | the worker's state: taking, paused, draining or drained (Pause, below) | notice: at each change of state, after every `pause` while not shutting down, and again after each hello while not taking; where the engine's terms list it |

- **A usage window** is a program's report of one window: its label, 1 to
  32 printable ASCII bytes; its length, an optional duration; its share
  used, optional basis points to 10,000; its reset, an optional wall
  time in nanoseconds since the Unix epoch, the provider's own; and its
  state, the registry's number.
- **Every logins notice is whole:** the current `sources` list, each name
  once, an empty list included. The engine keeps the sent list and at
  most one desired replacement, and sends the replacement only after the
  sent list's first inventory. While awaiting it, a snapshot naming
  exactly the previous sent list is stale and changes nothing; one naming
  exactly the sent list answers it; any other list is a link fault. Names,
  not request numbers, tell these ordered replacements apart.
- **Typed reasons keep their names across layouts:** a transcript
  refusal is `StartCause::transcript` and `RunFailure::transcript`; a
  program started without its tools is `RunFailure::untooled`; the
  failure's bounded detail carries the diagnostic.
- **A refused start is not kept.** An answer that refuses its start
  (busy, a duplicate among them, or invalid, at the entrance or as a
  start the agent refuses) crosses once. No acknowledge follows a
  matched refusal; the engine acknowledges and drops one for an unknown,
  crossed, fenced or already acknowledged attempt.
- **A call the run withdraws** ends on the worker: nothing crosses for it,
  and an answer the engine sends later is dropped. A call asked again by
  the same name crosses again: the engine answers it busy while it is
  still deciding the first, and from the record it kept once decided,
  never deciding it twice.
- **Call capacity is retryable:** past its capacity the engine answers a
  valid call `relayed` busy at its channel, run, attempt and name, keeps
  nothing of it, and starts no effect. A stale or foreign call, or one
  whose name passes its bound, is discarded first.
- **A call too large is never sent:** the worker's link answers a call
  whose input passes its call-input bound with an error, `call too
  large`, and one that otherwise cannot encode with `call refused`, each
  shortened to the answer bound, under the call's name; it sends no frame
  and keeps nothing to replay.
- **Refusals ride with turns:** a turn or an answer carries the message
  refusals the hub kept since the run's previous turn, at most as many as
  the run's inbox takes, and carries them again after a hello.
- **The account notices** (limited, account refused, unauthorized and
  usage) are relayed as the run's agent sends them and concern LLM
  accounts only; unsupported is the run's failure, never a notice. The
  engine turns a supplied span into a deadline of its own clock on
  receipt.

## Down, engine to worker

| Record | What it carries | Shape |
|---|---|---|
| assignment | task, attempt; the run's identity (Names); an optional workspace: its workstream key and items, the application's bytes; whether to save unfinished work; the ask for live content, one flag per kind; the charter, smith's bytes; the transcript when the run resumes: its current window's turns, from the last that opens a window, as one piece (below); the calls committed since its last turn, each with its name, tool and settled answer (a host's text and error flag, or a delivery's outcome and evidence); the parts kept since its last turn (Parts); the start's messages: those waiting in the task's inbox, oldest first, as many as the run's inbox takes, each with its name, its sender's label, its words and `finish_requested`, whether it asks the run to finish; its credential grants with their values | call, answered by `answer` |
| job | task, attempt; its kind; its spec, the application's bytes; its deadline; an optional workspace; its grants, the application's credentials only (Jobs) | call, answered by `job answer` |
| message | task, attempt; the message's name; its sender's label; its words; `finish_requested` | notice |
| relayed | task, attempt; the call's name; the engine's answer: its text for the LLM and whether it is an error, or busy, to ask again after a backoff | answer to a call |
| model given | task, attempt; the call's name; the model's record, an `Llm` of smith's charter at the worker's layout, or refused with the engine's words, or busy | answer to a model; where the worker's layout has it |
| turn kept | task, attempt; the turn's number | notice |
| turn busy | task, attempt; the turn's number: send it again after a backoff | notice |
| part kept | task, attempt; the part's number: the worker may forget it and every earlier part of the attempt; the engine has settled them, or wants none for an unknown or fenced attempt | notice, only to a worker that sent the part |
| part busy | task, attempt; the part's number: send it again after a backoff | notice, only to a worker that sent the part |
| output kept | task, attempt; the output record's number: the worker may forget it and every earlier one of the attempt; the engine has kept them, or wants none for an attempt not its task's live one | notice, only to a worker that sent the record |
| output busy | task, attempt; the output record's number: send it again after a backoff | notice, only to a worker that sent the record |
| acknowledge | task, attempt: the answer is durable, or not wanted | notice |
| cancel | task, attempt | notice, at most one per attempt on each connection; sent again on a redial that lists the attempt still unanswered |
| grant | task, attempt; a credential grant with its value (Grants) | notice |
| sources | the program sources this worker may be given, by name, the whole list: a source not in it is none of the worker's | notice, after each hello and on each change |
| check | a program source's name: check its login now | notice; `logins` follows |
| sign out | a program source's name: run the program's own sign-out in the source's configuration directory | call, answered by `signed out` |
| read list | a read's number; an endpoint; a grant whose value is a credential: read this account's model list once | call, answered by `list read` |
| read usage | a read's number; a program source's name: run the program's usage command on it once | call, answered by `usage read`; where the worker's layout has it |
| asked | task, attempt; the ask's number; the application's answer, its bytes, or refused: the attempt is not its task's live one, or the application answers none | answer to an ask, best effort: a number the hub no longer holds is dropped |
| restarting | `wait_ms` (Restart, below) | notice: at the engine's settled stop; where the worker's layout has it |
| figures | the worker's places, the engine's limits and its agent settings (Figures, below) | notice: the engine's first record on a ready channel where it has figures, and again when they change; where the worker's layout has it |
| pause | the mode: `pause`, take no new run or job; `drain`, pause and drain as a stop's drain does; `resume`, take work again | notice: at an owner's ask; where the worker's layout has it |

- **The engine's refusals travel as the records above:** a turn answered
  busy, a call answered busy or as an error, an answer acknowledged when
  the engine has finished with its attempt.
- **A start the engine cannot send is answered by the engine.** An
  assignment or a job that cannot encode, whose frame is past the room
  the engine's stream grants at once, or that skein's channel refuses at
  its entrance for anything but a full queue, is never sent: the
  engine's component answers it upward itself as an invalid start (cause
  `other`, zero turns and spend, nothing read or refused), and the
  worker sees nothing. Its words: `WHAT cannot encode: FIELD`, then
  ` REASON`, ` FIGURE`, `, bound BOUND` and `, wire ceiling CEILING`
  where known, figures with thousands' commas, WHAT `assignment`, `job`
  or `record`; or `assignment of BYTES bytes past the link's room of
  ROOM bytes`, or `assignment of BYTES bytes refused by the channel:
  REASON`, `job` for a job. A `read list` that cannot encode is answered
  upward as the agent's fault; any other record that cannot encode or
  that the channel refuses is counted and dropped.
- **A refused worker** is refused by skein's channel with jig's reasons
  (`wires.md`); there is no record of its own for it.

## A resumed start fits its room

The calls committed since a resumed run's last turn grow with the run's
work, not with a bound of their own. Before an assignment is measured
against the room, the engine fits it to its own stream room
(`jig_protocol_worker_wire::fit`):

- **Parts go first:** an assignment that does not fit whole is measured
  again without its sub-agents' parts, each sub-agent's all or none from
  the last call back, then without parts at all.
- **Then host answers are cut,** from the newest back: each is kept whole
  while the frame with it fits; the first that does not, and every older
  one, is cut. A cut body becomes the ASCII words `[this call ran; its
  answer of BYTES bytes was left out of this start]`, BYTES its length in
  plain decimal, and keeps its error flag. Every call keeps its name and
  tool, in order; a delivery's answer, and a host answer no longer than
  those words, stay whole.
- **What fits whole, and every job, is never cut.** One still past the
  room with every host answer cut is refused as above. The cut is the
  link's: the engine keeps every call as committed.

## Order

- **Each side sends in its domain's order,** and skein's channel keeps
  it: an answer after the turns it counts; messages in their order, a
  start's before those sent after it; a worker's `draining` before the
  answers of the runs its shutdown cancels; acknowledgements in the order
  of the commits they follow; a run's pieces of a turn before its turn
  record.
- **After a redial, kept records go again,** in order, after the hello:
  the hub's unacknowledged turns, parts, output records and answers, with
  the refusals the turns and answers carry, and the calls still waiting
  for answers. A retained part is settled locally instead where the
  engine's terms lack `part`, and an output record where they lack
  `output`. The engine then sends the worker's program sources, whole,
  and the current credential grants of every attempt it keeps. A sign
  out lost with its channel is not sent again: its answer names the host
  as not signed out. Each side drops what it has already seen.
- **Busy, sent again:** a turn, part or output record answered busy is
  held by the worker's link, which asks for it again after a jittered
  backoff; a call answered busy goes back to its run, which asks again.
  An answer left unacknowledged goes again after the next hello.

## Names

- **A run is named by its task's number, an attempt by its attempt's
  number,** both durable: a worker that reconnects after the engine
  restarted names its runs in its hello, and the engine matches them to
  the claims it restored.
- **A message is named by its number,** unique in the deployment, given
  as the engine commits it.
- **A call is named by the run,** as smith types it: its activation (the
  attempt's number), its completion and its position within it, encoded
  by the worker's routing as smith's bytes. The channel and the engine
  carry and echo those bytes, at most 64, and the hub matches a relayed
  answer by them; they are decoded back on the worker for a resumed run's
  committed calls, and in the engine, where the call's key (its
  completion and position) keys its effects.
- **A run's identity,** which smith's start carries for the provider's
  prompt cache, is the first 16 bytes of the SHA-256 digest of the
  deployment's 16-byte id, the task's number and its conversation's
  first attempt's number, each number 8 bytes big-endian, in that order
  (`jig_protocol_charter::run_identity`). So a conversation's attempts
  share one identity, and no two conversations do.
- **A channel is named by the engine** with a token it never reuses.

## Grants

- **A grant** names its number in its owner's table (an LLM account's
  source, or one of the application's credentials), a generation, how
  long it is valid where it lapses, and its value, whose arm names its
  form and so its table: `credential`, an LLM credential with its scheme,
  `bearer` or `key`, and its secret bytes, with no account's id;
  `application`, one secret of the application's; or `program`, a
  program source's name, which is no secret and names the source's
  configuration directory under the worker's programs directory.
- **The engine fills a value in as it encodes,** from the table the form
  selects, or takes a program source's name from the form. A value whose
  arm, scheme or program name differs from the grant's form is not sent;
  a grant whose generation the table no longer holds is left out, since
  a newer one follows it.
- **The worker takes the values out as it decodes,** into its table of
  the same owner, by number, at most the two newest generations of each;
  a program grant takes no entry, its name handed to the agent as its
  program value at start and on renewal. No domain and no root sees a
  value: the hub hears the grant's name, and the worker's protocol layer
  hands values to its agent capability in the form it takes.
- **Validity crosses as a duration,** the time left on the writer's
  clock, which the reader turns into a deadline of its own.
- **An entry goes** when its token has expired on the holder's clock or
  a newer generation pushes it out; a key, which does not lapse, also
  when no attempt the worker hosts holds a grant of it and no read of it
  is under way.
- **Grants cross only where the worker's secret does:** in one process,
  or over the stream the worker's configuration gives the link.

## Bytes of other owners

jig's components never decode these; they cross as bytes in their
owners' versioned encodings, which the opening states and checks
(`wires.md`), and are converted by `layouts.md`'s plans.

- **smith's charter,** made by the engine's charter translation, decoded
  on the worker as the agent starts, against the endpoints of the
  worker's agent configuration.
- **smith's turns,** encoded on the worker as the agent hands each up;
  beside them the record carries what the engine reads (number, spend,
  the last message read, whether it opens a window).
- **A resumed window crosses as one piece:** each turn's bytes after its
  big-endian `u32` length, the resume limit bounding the whole piece
  with each length counted. A piece whose lengths do not end exactly at
  its end is a transcript that does not decode.
- **A run's result** is smith's result in its charter's version, decoded
  in the engine as the answer arrives; one that does not decode fails its
  attempt as invalid.
- **An assignment whose charter, transcript or a committed call's name
  does not decode** is refused invalid by the worker, naming which,
  before the agent starts.
- **A call crosses as the run wrote it:** its name, the tool's name as
  the charter declared it, whether it writes, and its input, the JSON
  the LLM wrote; the engine decodes name and input as it arrives. An
  answer crosses as the engine's text for the LLM with its error flag.
- **The application's parts** (workspace items, what a run left and
  saved, a delivery's evidence, a preparation's resource, guides, a job's
  spec and result, an ask and its answer, the hello's application bytes,
  an application grant's secret) are encoded and decoded by the
  application's protocol layers, never by jig's components.
- **Live content:** a piece carries its turn, retry, kind (`text`,
  `reasoning` or `input`) and smith's 64-bit offset; the wire carries all
  three kinds, and a worker never sends a kind its agents do not build.
  The ask for live content is not flow control: a worker asked for
  nothing sends no piece, and one asked sends pieces best effort, as all
  facts: only while its output queue leaves room for everything else,
  dropped and counted otherwise.

## Jobs

A job crosses as a run does, by records of its own:

- **Its kinds, in the hello:** each a number the application gives, with
  its bounds; none for a worker without a job capability. The engine
  places a job only where its kind is declared and those bounds cover it.
- **Down, a `job`** in place of an assignment: no identity, charter,
  transcript, calls, messages, live ask, LLM account or program source,
  and no save. Its grants are the application's credentials its
  workspace needs. `cancel` and `acknowledge` are a run's, by task and
  attempt.
- **Up, a `job answer`:** no turns, spend, fence or refusals. Its typed
  failures: its workspace not prepared, transient or permanent; failed,
  as the job said; its deadline passed; its result past its kind's
  bound; not started, or ended without its capability's word;
  undelivered, its delivery stale, refused or failed; cancelled, by the
  engine, for lost contact or for shutdown. Its invalid start: a kind the
  worker does not run, a spec or deadline past its kind's bounds, invalid
  grants, or a start refused with bounded detail.
- **Hosted, it is listed** in the hello as a run is, its phase preparing,
  starting, active, ending or answered, never waiting.
- **No turns, calls, live content or account notices** cross for a job;
  its output goes up as `output` records before its answer.

## Parts

A run whose agent tells its turns' parts sends them up, and a resumed
run is given back those kept since its last turn.

- **An assignment's parts travel in one byte field,** `Assignment.parts`,
  at most 4,096 `KeptPart` records, each after its big-endian `u32`
  length; empty when the run starts fresh or the worker's layout lacks
  the field.
- **Numbered apart from turns,** from one in each attempt. A part's
  `turn` is the number its turn will have, the last turn told plus one,
  so a part of turn `n` is moot once turn `n` or a later one of its
  attempt, or any turn of a later attempt, is committed. Thread zero is
  the main thread; a sub-agent's parts are grouped by `call`.
- **Kept until acknowledged, as a turn,** counting with the run's turns
  against what the hub keeps unacknowledged; parts and turns go up in
  the order the agent told them.
- **An assignment's parts** are those the engine kept for the task since
  its last committed turn, by attempt, then number, each with the
  attempt that told it.
- **Only where the other side has them:** a worker whose engine's terms
  lack `part` asks its agents for none. For an assignment, the engine
  drops the kept parts the worker's layout refuses and sends the rest;
  where the worker's layout has no `parts` field, an assignment with
  kept parts is refused.

## Output

- **A job's processes' output** goes up one `output` record at a time,
  numbered within its attempt from one, in the order the hub sends them,
  apart from turns and parts. `process` is the process's number within
  the attempt, from one; `at` the record's offset in that process's
  output. Its part is a record of the engine's output log, with its
  meanings, order and bounds: a begin (a label and its start time), a
  chunk (bytes in runs, each a pipe, stdout or stderr, and a length), a
  gap (bytes lost), or an end (how it ended: exited with a code,
  signalled, past its deadline or cancelled; when; bytes read and
  dropped).
- **The hub keeps each until `output kept`,** sending it again after
  every hello and after a backoff on `output busy`, within the
  deployment's `output.room_bytes` a job. A job's answer goes once all
  its output is kept.
- **The engine keeps each record once:** a record of its task's live
  attempt that follows the last it kept is written, and acknowledged once
  durable; a copy at or below the last kept is acknowledged again and
  written nowhere; one past the next is answered `output busy`; a record
  of any other attempt is acknowledged and kept nowhere.
- **A chunk on the link** is at most `output.chunk_bytes` bytes, in at
  most as many runs, within the schema's ceilings.
- **Only where the other side has them:** a worker whose engine's terms
  lack `output` settles each record locally at once and keeps nothing.

## Figures

- **What a worker builds its host from.** `places` is the worker
  setting's cap on how many runs it may host at once. `limits` is every
  limit the engine holds, each by its dotted name as a configuration's
  overrides name it, jig's and the application's, at its figure in
  force, in no order: a worker applies the names it knows over its stock,
  skips one it doesn't know, and keeps its stock for one not named.
  `agents.profile` is smith's profile figures by dotted name over smith's
  `standard` profile; `agents.endpoints` the engine's endpoints, in the
  engine's order, each with its address and the limits the worker's
  agents take on it.
- **A figures opening** (`opening: figures` in the credential, which
  every build lays out alike) is checked for the name, the secret and the
  wires; its `io.output` is not compared, and its terms are judged for
  `figures` alone. The engine sends `figures` with that worker's places,
  then finishes and closes the channel; no hello is awaited, and the
  fleet hears nothing. A frame past the engine's room is unsent and the
  connection closes as full. Before the engine has figures it refuses
  such an opening *starting*, and the worker redials after its pause.
- **On a link,** `figures` is the engine's first record once the channel
  is ready, where it has figures, and new figures go to every ready link
  as they change. A running worker hands each to its owner; its hello
  still states what it runs.

## Pause

- **`pause` asks; `paused` tells.** The pause is kept by the worker's
  hub, not its link: it outlives a channel's loss, and a worker's restart
  ends it. Drained, a worker stays linked and takes nothing until told
  to resume or stopped; nothing here stops a process.
- **Where the worker's layout lacks `pause`,** nothing is sent, and the
  engine's owner is told the worker was not paused; the engine's
  placement follows the ask either way. A worker that is paused and
  linked to an engine without `pause` refuses that engine's assignments
  as busy while its pause stands, spending no try.

## Restart

- **`restarting` carries `wait_ms`,** the engine's restart wait in
  milliseconds: how long after its link drops the engine asks the worker
  to keep its runs. It goes on every channel open with its hello heard,
  once per stop, after the word is durable and before the workers' part
  closes; asked again, it goes again, and the worker keeps the last.
- **The word is its channel's.** At that channel's loss, whatever its
  cause, the worker's grace clock runs for the longer of the wait and the
  grace, in place of the grace; a wait shorter than the grace never
  shortens it. The next channel starts with no word.
- **The stop bound the hello states is unchanged:** it bounds a link lost
  without the word, and a stop.

## The stop bound

The stop bound a hello states counts from the last frame the engine may
have heard from the worker: the longer of its ping interval, its silence
deadline and its grace together, and its drain's bound; then the longer
of its agents' stop graces and a delivery's deadline; then a save. The
engine's grace, counted from when it notices the link lost, must be
strictly longer, and the engine refuses a hello whose stop bound is not.

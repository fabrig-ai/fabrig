# LLM calls

Provisional, 2026-10-07, revised 2026-10-20. `smith-protocol-llm` is the
agent's component for LLM calls. It translates `smith-domain`'s LLM
vocabulary to skein's LLM client and back:

- a completion asked for, and its cancel;
- the completion, the failure or the cancellation that answers it.

skein's LLM connection component carries each call: connecting, TLS and
deadlines (skein's `llm/connection.md`). This component writes tools'
schemas, decodes what the LLM calls, and renders what the tools return.

## 1. In one page

- **Translation.** A completion the domain asks for becomes one call of
  skein's client. Its blocks, usage and stop come back as one completion,
  or as one failure with its class and evidence. Retrying after a terminal
  is the session's (domain/session.md, section 4). The summary-option
  fallback is part of the same call (section 6).
- **Schemas are the protocol layer's:**
  - smith's own tools' are written here, stating the limits they meet;
  - `finish`'s is generated from the result contract;
  - host tools' pass through as the charter declared them.

  A conversation's tools are fixed for its life.
- **A stable prefix.** Within a conversation's window, what comes before
  the history never changes, the history only grows, and encoding is
  byte-deterministic, so a provider's cache can serve each prompt's
  prefix (section 2.2). A compaction's request is the window's prompt
  with its owed results and the summary instruction appended, asked with
  the tool choice `None`; on the Anthropic dialect that choice costs the
  messages' cache once per window.
- **Decoding is total.** Every call the LLM writes becomes a typed call, or
  an invalid call with typed problems for the domain to answer, an
  oversized call included.
- **Rendering writes words, not decisions.** The domain decides what an
  outcome keeps, such as how much of a command's output (domain/tools.md,
  section 4). This component writes that as text, and passes text the
  domain wrote as it was written.
- **Credentials come from the grant table,** read when a call starts
  (channel.md, section 6): a bearer or a key, each sent as its scheme
  says (section 7).
- **Provider-neutral.** The endpoint's dialect is the agent's
  configuration's (agent.md), and skein's client speaks it.
- **The direct backend only.** A run whose grant names a program source
  makes its completions in the program, and none here (programs.md).
- **An account's failures are notices too.** An exhausted account,
  a refused one and an unauthorized credential go up as failures and as
  the domain's notices, limited, refused and unauthorized; a request the
  provider does not support goes up naming its field, and is never a
  notice (section 6).

## 2. Prompts

A completion's prompt is built from what the domain gives:

- **the system text,** which the domain wrote (../domain/run-start.md, 1.3);
- **the messages,** in order. Each block is translated, and a provider's
  replay goes back only to its own dialect, with Responses display lists
  empty (skein's `llm/wire.md`, 1.8);
- **the tools offered,** with their schemas (section 3), and the
  completion's tool choice;
- **the model, and the prompt's output cap,** the charter's `output` for
  that model (charter.md, section 2): a dialect that takes an output cap
  sends it, Anthropic's as `max_tokens` (skein's `llm/wire.md`, section 1);
- **the endpoint's options,** from its configuration, and the reasoning
  effort the conversation's LLM asks for in its charter (charter.md,
  section 2);
- **the affinity,** the conversation's (2.1).

**No empty turn.** A message the domain gives with no block goes with
one text block in its place, `[an empty turn]`, so no request carries a
message with no content, whatever made it: an answer whose provider
sent no block, one whose only blocks were dropped reasoning (section 6),
a history restored as it was written. Anthropic refuses an empty
message on every attempt, and skein's client refuses one at admission
as `empty-message` (skein's `llm/admission.md`, 2), so a history holding
one could otherwise never be sent again. The marker is the request's
alone: the history keeps the message as it came, and the marker counts
in the request as any block does, in skein's admission and in the guard
(section 6). A carried-over history marks its own first
(../domain/session-context.md, 1.2), so this meets only what that did not. A
program backend sends none of these messages, keeping its own history
(programs.md), so this is the direct backend's.

### 2.1 Affinity

- **One key per run tree, one thread per conversation.** `Affinity { key,
  thread }`: the key is the run tree's identity, 16 opaque bytes, from
  the host's start or minted by the run from its seeded random state
  (../domain/run-start.md, 1.2); the thread is the conversation's ordinal, main's
  being 0. The session puts the affinity unchanged into every prompt of
  the conversation (domain/session.md, section 2). This component passes
  it on and never makes one.
- **Each dialect renders it** (skein's `llm/README.md`):
  - OpenAI: the key as the body's `prompt_cache_key` and as the
    `session_id` header, which keeps the run's calls on their cached
    prefix;
  - Anthropic: no effect on the wire.

  The names `session_id`, `session-id` and `thread-id` are reserved: an
  endpoint's configuration that sets any of them is refused.
- **No static cache key.** An endpoint's configuration carries none.
  Affinity is the run's, not the endpoint's, and is never derived from a
  credential or a path.

### 2.2 The stable prefix

- **Fixed within a window:** the model, the endpoint's options, the
  affinity, the system text and the tools offered. History is
  append-only: the prompt for a completion is the prompt before it, then
  that completion's blocks, then what was appended after them.
- **Dynamic guidance is appended,** as messages after the latest
  results: budget notes, a final turn's note, a wind-down's. It is never
  placed in the system text or a tool's description, which are written
  once, when the conversation opens.
- **A window boundary is the one exception.** A compaction opens a new
  window, whose prompt starts afresh from the task, the summary preamble
  and the summary (../domain/session-context.md, section 1).
- **A compaction asks with `None`.** Its request is the window's prompt,
  with the results owed to it and the summary instruction appended
  (section 5), asked with the tool choice `None` whatever the
  conversation's (section 3; ../domain/session-context.md, 1.2). The tool choice is
  not among what a window fixes:
  - on the OpenAI dialect, which keeps the tool choice outside the
    cached prefix, the request reads the cached prefix;
  - on the Anthropic dialect a changed choice keeps the cache of the
    tools and the system text and loses that of the messages (skein's
    `llm/wire.md`, 1.7), so the compaction writes its window's messages to
    the cache again. The design accepts that cost, once per window.
- **Byte-deterministic.** The same prompt becomes the same bytes:
  translation here, rendering (section 5) and skein's dialect encoding
  are functions of their input alone, with a fixed order of fields and no
  clock or random value.

### 2.3 Cache markers

- **Anthropic's breakpoints are skein's.** The Anthropic dialect puts
  `cache_control` on the last system block and on the prompt's tail,
  never more than four, with the dialect's default lifetime (skein's
  `llm/README.md`). Where they go is a function of the prompt's shape, so smith
  places none.
- **OpenAI** caches a prefix on its own, routed by the affinity (2.1).

## 3. Tools' schemas

| Tool | Its schema says |
|---|---|
| `read` | `path`; optionally `offset`, the first line, counting from 1, and `window`, in bytes, at most the read ceiling |
| `list` | `path`; optionally `depth`, in levels beneath it, and `glob` |
| `search` | `pattern`; optionally `path` and `glob`, to search within |
| `write` | `path`, and `content`, the whole file, at most the tool payload in bytes |
| `edit` | `path`, and `edits`, each an `old`, a `new` and optionally `all`, in the dialect's edit format |
| `remove` | `path`, a file read at its current version or an empty directory (domain/tools.md, section 3) |
| `shell` | `command`; optionally `timeout_seconds`, at most the effective maximum, `output_bytes`, at most the output ceiling, and `yield_seconds`, at most `job_wait` |
| `job` | `job`, the number of a job its session answered `running`; optionally `wait_seconds`, by default `job_poll` and at most `job_wait`, `output_bytes`, at most the output ceiling, and `stop`, a boolean |
| `finish` | `outcome`, holding one of the result contract's forms (below) |
| `deliver` | the change's fields, its optional ones not required, each described by its bounds and then its line where the charter gives one (`charter.md`, 2.1) |
| `wait` | nothing |
| `sub_agent` | `brief` and `tools`, among the workspace's families; optionally `llm`, among the charter's models, `max_turns`, in completions, and `max_seconds` |
| a host tool | what the charter declared, with `"type": "object"` put at its top when it has none (below) |

- **Every tool's schema is an object schema:** `"type": "object"` at
  its top, and no `oneOf`, `allOf` or `anyOf` beside it, in every
  dialect. Anthropic's Messages API refuses a request one of whose
  tools' `input_schema` lacks the first, with
  `tools.N.custom.input_schema.type: Field required`, and refuses the
  second; the program backend serves its tools under the same rule
  (programs-claude-code.md, 1.3). smith's own schemas are written so, `finish`'s
  included (below). A host tool's declared schema, an object, is
  normalized as the program backend's server normalizes it:
  - with no `type` at its top, it is sent with `"type":"object"` as
    its first member and the declared members after it, in their
    order: `{}` is sent as `{"type":"object"}`, and
    `{"properties":{"a":{"type":"string"}}}` as
    `{"type":"object","properties":{"a":{"type":"string"}}}`;
  - with `"type":"object"` at its top, it is sent as it came;
  - with another `type` at its top, a `type` there twice, or a top-level
    `oneOf`, `allOf` or `anyOf`, it is refused when the prompt is
    translated, as a schema whose root is not an object is, and no
    request is made. Nested combinators, beneath a property, are kept.

- **Descriptions say what the domain enforces, with units and limits.**
  Every parameter has a description, and each limit it meets is given
  with its unit and its maximum: the read ceiling, the tool payload, the
  output ceiling, the deadline's maximum, `job_poll`, `job_wait` and
  `jobs`. They
  are the effective values (section 8), written in when the conversation
  opens, so the LLM meets no hidden cap. Paths are described as
  domain/tools.md, section 2 says: with one directory, relative to the
  working directory, whose name is never shown; with several, the
  working directory named and the others as `/name/...`. The
  descriptions also say that a `write` needs the file's current version
  read, that an `edit` needs each `old` to match once in the file as it
  is, and that output past a limit is cut and marked.
- **The facts each description states,** beside its limits:
  - `shell`: `timeout_seconds` and `yield_seconds` are in seconds. The
    timeout's default is `shell_timeout` and its ceiling
    `tool_deadline`, each in seconds, within the session's remaining
    time. The yield's ceiling is `job_wait`, in seconds, and it has no
    default: without a yield the call waits for the command's end. A
    command still running at its yield is answered `running` with its
    job's number, and goes on as that job under its timeout, counted
    from its start;
  - `job`: that it reads a job's output since its last answer, and its
    end once it has ended; `wait_seconds` in seconds, its default
    `job_poll` and its ceiling `job_wait`; that a
    poll is best asked to wait about as long as the job has left, so
    that one poll sees its end, and needs no deliberation of its own; that beside any other call of its response
    it waits no longer than they run, so such a poll costs nothing, and
    that it waits as it asks only in a response of `job` calls alone;
    `stop`, which
    stops the job and answers its end; and `jobs`, the most a session
    may hold, a job holding its place until an answer reports its end;
  - `wait`: “Wait for a message. Unless one comes within the run's
    waiting time, this ends the run and stops every command it left
    running: never use it to wait on a command.” A local job's end is
    collected with `job`, and a program's background command is waited
    on with a foreground shell call; neither is a message to the run,
    and a `wait` while either runs is refused (domain/run-messages.md,
    1, *Before going idle*). The words say plainly that it ends the run
    (the request of 2026-12-05, whose agent called it to wait on its
    own tests);
  - `search`: that it runs `rg`, and that its `pattern` is a regular
    expression;
  - each path field: that `.` and the empty path both name the working
    directory; that its byte bound counts each name, `.` and `..`, with
    one separator between each two, and a repeated, leading or trailing
    separator as nothing; and that the path must keep the same bound
    once resolved, `.` and `..` taken out, from the workspace's root
    (domain/tools.md, section 2).
- **Batching is invited.** The descriptions say that independent reads,
  listings and searches may be called together in one response, and run
  side by side, and that writes, edits and commands may be called
  together too, and run one at a time in call order (domain/session.md,
  section 5): a change's edits across its files, then the command that
  checks them. They say that a write that fails, or any call answered
  as invalid, leaves the writes and commands after it in its response
  not run. They also say that a `job` call without `stop` is a read,
  and runs beside them, that one with `stop` is a write, and that a job
  running between calls holds no place in a later batch. No description says that a tool runs alone unless the
  session runs it alone, and none asks the LLM to call a tool by itself.
- **The edit format is the dialect's.** Each dialect is offered the edit
  format its models are measured to handle best, old and new text or a
  patch, and every format decodes to the same typed `edit`
  (domain/tools.md, section 3). Until a measurement chooses otherwise,
  every dialect is offered `edits` as old and new text.
- **`sub_agent { brief, tools, llm?, max_turns?, max_seconds? }` asks for
  a share.** `max_turns` and `max_seconds` are the share asked for, with
  no maximum in the schema; the run clamps each to what is left above
  its reserve (domain/run.md, 5.3). The child is shown its effective
  share in its system text, and every sub-agent's result ends with a
  usage line. Its spend share is the spend left above the reserve,
  never asked for and never shown (domain/run.md, 5.3). There is no `agents` field: a sub-agent never
  opens sub-agents (section 4). The brief is the child's text in its
  window's host part, and its schema states that bound: a brief past it
  is invalid, too large (limits-derivation.md, 1.9).
- **`wait`'s result is deferred.** The run withholds it until a message
  arrives, and then the result and the message go in one request, so an
  exchange costs one completion (../domain/run-messages.md, section 1). Its
  description says that it returns with the next message.
- **The tool choice narrows; the tools never change.** A conversation is
  offered the same definitions for its life. Which of them a completion
  may call is skein's neutral `ToolChoice`: `Auto`; `None`, for a child's
  final turn and for a compaction (2.2); or `Only(names)`, for a
  wind-down's `finish` and, when granted, `deliver` (../domain/budget.md
  ). A dialect that cannot express `Only` renders `Auto`, and
  the session answers a call outside the set as not run.
- **`finish`'s schema is generated from the contract** (charter.md, 2.1).
  It has:
  - one branch per form allowed;
  - each verdict's label as one of a closed list, and each item's kind
    likewise;
  - each required field by name, with its bound as a JSON Schema
    `maxLength`;
  - for a report or failure rule with no fields, no `fields` property or
    requirement.

  These alternatives, a `oneOf`, go in one property, `outcome`,
  required, beside nothing else, so that the tool's schema is an object
  schema (above). The tool's schema is, byte for byte, the one the
  program backend serves (programs-claude-code.md, 1.3):
  `{"type":"object","properties":{"outcome":ALTERNATIVES},"required":["outcome"],"additionalProperties":false}`,
  ALTERNATIVES the `oneOf` object. The schema is written with skein's
  JSON writer, measured first, and the counts the run admits it by
  include the wrapper's bytes, since they count the schema as sent
  (limits-derivation.md, 1.9).
- **Names are unique across sources.** A charter that declares a host tool
  named like one of smith's is refused at the entrance (domain/run.md,
  5.1).

## 4. Decoding

- **The input is kept as the LLM wrote it,** bytes that may be malformed,
  and decoded with skein's JSON tokenizer, which keeps an explicit bounded
  stack.
- **Problems are typed and named:**
  - an unknown tool;
  - input that is not an object;
  - a missing field;
  - a field of the wrong type;
  - a value out of range;
  - input too large, with its size and the bound it passed;
  - input cut off by the output limit;
  - nesting asked for.

  The domain answers each as an error the LLM can fix. Unknown fields are
  ignored, but for `sub_agent`'s `agents`, which asks for nesting.
- **An oversized call is the call's problem, not the completion's.**
  skein's client delivers a call whose arguments pass the bound on one
  call's input as an oversize block: its name, its provider id and its
  size, the arguments elided and never held. The completion completes,
  and its other calls are decoded as usual. The block decodes to an
  invalid call whose problem is *too large*, with the size and the bound,
  and the LLM is told how to make it fit: a smaller `write`, or an
  `edit` (domain/tools.md, section 4).
- **A call cut off** by the output limit, which skein delivers as
  `Block::Cut`, decodes to an invalid call whose problem is *cut off*,
  with the bytes of input it had. The session keeps a note and an error
  result in its place, so the history stays replayable
  (domain/session.md, section 4).
- **Neither goes back as it came.** skein refuses a history that holds
  an oversize or a cut block (skein's `llm/vocabulary.md`, 1.4), so this component
  replaces each when it builds a prompt from history: a call with its
  provider id and its tool's name, and an empty object as its input,
  followed by its error result, which says what was wrong and how to
  make the call again. A transcript keeps the same (transcript.md,
  sections 2 and 5).
- **A dropped reasoning item,** `Block::Dropped`, where the model's
  declaration opts in (limits.md, 2.1), never enters history: the
  completion is kept without it, and the drop is a fact the event stream
  tells (events.md, section 3.9).
- **Nesting is refused.** An `agents` field in a `sub_agent` call, or a
  sub-agent's call of `sub_agent`, which it is never offered, is invalid
  with the problem *nesting*, which tells the LLM that a sub-agent does
  its work itself (domain/run.md, 5.3).
- **The empty path is the working directory.** A path field whose
  value is the empty string, `""`, decodes to the same typed path as
  `.`, the working directory itself (domain/tools.md, section 2), and is
  never refused as a bad value.
- **A host tool's input** is checked only to be a JSON object within its
  bound, and is relayed as bytes (domain/run.md, 5.2).
- **A result for `finish`** is decoded into the domain's result: its form,
  label, text, fields and items. The domain judges it against the contract.
  The form is the input's `outcome` member, as the schema asks. An input
  object with no `outcome` member is read as the form itself, so a
  scripted peer's bare form, `{"form":"report","text":"done"}`, still
  finishes; an input holding neither `outcome` nor `form` is invalid,
  with the problem *missing field* `outcome`. Any other member beside
  `outcome` is ignored, as unknown fields are.
  A report or failure rule with no fields accepts an absent `fields` as
  empty, and also accepts an empty `fields` object. A rule with fields
  requires the object.

## 5. Rendering

- **A workspace tool's outcome** becomes the text the LLM reads:
  - lines with their numbers, which lines of how many, and the line the
    next window starts from;
  - a tree's entries, as paths beneath the directory listed, and how many
    more there were;
  - search matches;
  - what a write or an edit changed, and for an edit that failed, which
    of its edits and why;
  - a command's exit, and the head and tail of its output, saying what was
    dropped between them;
  - a command answered `running` names its job and the action to take:
    “job N running; use `job` for output and exit.” Its output so far
    follows. A `job` answer gives its output since its last answer,
    then `running`, or its end: its exit, its deadline passed, stopped
    or cancelled;
  - a request clamped to a ceiling, saying so and naming the ceiling;
  - a failure with its output;
  - a command or a `job` wait a drain or a crash cut (domain/turn-parts.md,
    sections 3 and 4): `interrupted by a worker restart after N s`, N its whole
    seconds, or `interrupted by a worker restart after an unknown time`,
    then its output so far as a running command's is rendered, its head,
    what was dropped and its last bytes, and that it may be run again.

  The same rendering serves a live call and a resumed transcript
  (transcript.md, section 5).
- **A path's failure names the path it resolved to:** relative to the
  working directory when there is one directory, as `/name/...` when
  there are several, so a directory's name written as a prefix shows as
  the path it made.
- **Valid UTF-8 passes through.** Text goes to the LLM as it is,
  multi-byte characters included, so what the LLM copies from a result
  into an `edit` matches the file. Only invalid sequences and control
  characters other than a newline and a tab are escaped, visibly.
- **Oversized output is cut, never refused.** A rendered result longer
  than its bound (section 8) is cut at a character's boundary, with an
  explicit marker saying how many bytes were left out, and the request
  goes. Startup checks that each tool's outcome at its caps renders
  within the bound, so the cut is a safeguard, not a tool's limit.
- **A compaction's results are cut to its room.** The results owed to a
  compaction are rendered within what the window leaves above the
  compaction's history, less the summary instruction, each cut with its
  marker as the rest require; its summary is its output, beside its
  prompt (limits.md, 2.1, and limits-derivation.md, 1.9). Only
  that request's tail and its tool choice change: the history before it
  is as it was sent, so the cached prefix holds, but for the messages'
  cache on the Anthropic dialect (2.2).
- **Deterministic.** Within a release, the same outcome renders to the
  same bytes, live and on resume, as the stable prefix needs (2.2).
- **An invalid call** is rendered with its problem, naming the field; too
  large names the size and the bound, and what to do instead.
- **Not run and withdrawn** are short fixed texts saying which. A call
  outside the tool choice is not run, and its text says which calls may
  be made now. A write or a command not run after a failed write
  (domain/session.md, section 5) names that call by its position among
  the response's calls, counted from 1 over every call the response
  holds, invalid, oversized and cut ones included, and by its tool:
  `not run: call <n> (<tool>) failed before it; this call's changes
  were not made`.
- **Text the domain wrote,** a served tool's or a host tool's, goes as
  written, its error flag mapped to the dialect's.

## 6. Completions and failures

- **Measures precede terminals and later entrances.** `measures_drained`
  requires the component's queued measures to reach the event sink before
  a call terminal or a later entrance is handled. The protocol world
  holds this with a complete sink held, in both native dialects, in
  `smith-protocol-llm-world`,
  `component_peer::measures_drain_before_terminals_and_later_entrances_under_pressure`.
- **A prompt is recorded before its request is released.**
  `prompt_recorded(owner)` requires the original encoded prompt to be
  recorded before that owner's request is sent; a later entrance cannot
  overtake it. The protocol world withholds recording and checks one
  byte-identical request in order in `smith-protocol-llm-world`,
  `component_peer::prompt_recording_releases_one_original_request_before_later_entrances`.

- **Blocks** come up as skein's client completes them: text, refusals,
  calls, oversized and cut calls, dropped reasoning, replay. The completion follows, with the stop
  reason (the LLM ended, called tools, ran out of tokens, or refused) and
  the usage: input, cache read, cache write, output and reasoning tokens,
  each one reported or not (skein's `llm/README.md`).
- **Text in flight** is counted for the run's facts, never carried to
  the domain (channel.md, section 8). The deltas go beside the domain,
  to the service, which hands them to two consumers, each by its own
  ask:
  - **the event stream,** as `text.delta` records, only under the
    capture policy or when a front end asks (events.md, section 3.5);
  - **the channel,** as live content, when the start's ask names the
    delta's kind (channel.md, section 4). The service coalesces and sends
    pieces; this component only hands over the deltas, each with the call
    it belongs to and its kind, and the service names each call's turn and
    retry from what the domain told it.

  `Deltas.text` selects text measures when the event sink or channel asks,
  preserving the event sink's capture policy for every conversation.
  `Deltas.input` selects `Call` (provider index, id and name from `ToolStart`)
  and `Arguments` (index and bytes from `ToolArguments`), for the channel
  only. The service applies the channel's main-ordinary-completion rule:
  sub-agents and compactions produce no channel pieces. The component
  only hands over selected measures; it coalesces none and knows no turn
  or retry. The event sink ignores input measures. No reasoning delta is
  handed over (section 12). Nothing of any delta reaches the domain beyond byte counts.
- **The guard, before an ordinary request is sent.** When the session
  gives a request the line, its last prompt's reported size and where
  the new part starts (../domain/session-context.md, 1.1), this layer measures the
  new part, the last answer and every block after it, as the request
  encodes them: the request's encoded body less the encoded body of the
  same request cut where the new part starts, each as skein's client
  measures a request before it is sent, a byte a token. So each block's
  text counts with its escapes, and its framing as encoded, as the
  prompt's allowance counts a whole prompt's (limits-derivation.md, 1.2). When the
  last prompt's size plus that measure passes the line, the request is
  not sent: the call fails as *context too long*, with evidence
  `unsent`, and its detail names the line and the measure. The same
  encoding serves the measure and the request, so the measure is the
  request's, not an estimate of it.
- **Measured for the event stream:** the request's bytes as encoded,
  measured before it is sent; the time to the response's first byte; and
  the largest gap between its events. They go to the event sink beside
  the session's facts for the attempt, never to the domain, and decide
  nothing (events.md, section 3.5).
- **Failures** keep the class and the evidence skein's client gives them:
  - the classes: unavailable, timed out (with its phase), overloaded,
    rate limited (with how long to wait), exhausted (with when it may be
    used again, only when its provider said), refused, unsupported
    (naming the field the provider does not take), context too long,
    invalid, unauthorized, a local limit, a protocol breach;
  - skein's `Limit { which, bound }` becomes the domain's local limit,
    naming the limit that fired by its kind and giving its bound;
  - skein's `TimedOut { phase }` becomes timed out with the same phase;
  - the evidence: unsent, possibly sent, or a response received with
    its HTTP status, `Evidence::Response { status }`, which every
    failure after a response's head carries, with the provider's error
    code and its request's id where it gave them.

  The session's classes are these, unchanged (domain/session.md,
  section 4).
- **A Responses summary refusal is a transport fallback.** On the first
  pre-stream refusal naming `reasoning.summary` on an attempt that sent
  it (skein's `llm/wire.md`, 1.8), remember that the configured endpoint,
  credential account and exact model do not accept it. Keep that fact for
  the worker's lifetime, across credential generations, and do not apply
  it to other endpoint, account or model tuples. Give the operator one
  notice on the transition, containing neither provider text nor a
  credential. Without advancing the prompt's history or giving the
  session a failure, measure and submit the same call once without the
  summary option. Its whole deadline and cancellation still belong to
  the original call. A pending replacement can expire or be cancelled
  without sending; the session gets one terminal. The replacement and
  all other failures follow the ordinary policy.
- **The summary option takes no room.** Derived room, startup framing
  and the guard measure the ordinary request, without the summary
  option, so briefs and wakes are sized as if it were never asked. At
  dispatch, when the request with the option passes a request or head
  limit the ordinary one fits, the same call is measured and sent
  without it. This is local: no provider call, no refusal notice and
  nothing remembered.
- **A failure's detail is the operator's.** The provider's text goes up
  with the failure, within skein's failure detail (limits-derivation.md, 1.2). The
  operator's line on standard error shows it clipped (limits.md, 2.4),
  and the event stream keeps it whole only under content capture
  (agent.md, section 6; events.md, section 3.10). It never enters a
  prompt.
- **A request refused before it is sent names its cause.** Skein's
  client refuses one at admission with its cause (skein's
  `llm/admission.md`), and this layer refuses one of its own where it
  cannot build the request. Each of its own is a cause too, named as
  skein's are: lowercase ASCII letters and hyphens, at most 24 bytes,
  and none of skein's names:

  | Name | Refused when |
  | --- | --- |
  | `choice-not-served` | the completion's chosen tool is not among those served |
  | `tool-name` | two tools are served under one name |
  | `host-schema` | a host tool's schema is not a plain object (section 3) |
  | `not-object` | a schema or an input is not a JSON object |
  | `deliver-contract` | `deliver` is offered without its contract |
  | `failed-write` | a failed write's feedback has no call before it to follow |
  | `feedback` | a result's error flag is not its feedback's |
  | `result-replay` | a tool's result carries a provider's replay (unsupported) |
  | `read-line` | a read is rendered from line zero |
  | `guard` | the guard's start is past the messages, or its sizes out of order |
  | `observation` | an observed count is past the history |
  | `fixed-schema` | the fixed empty schema is refused |
  | `completion-result` | a completion holds a tool's result |
  | `unknown-endpoint` | the call names an endpoint the connection does not hold |
  | `owner` | the call's owner is already calling |
  | `grant` | the call's grant cannot be used: out of bounds, stale, full or of another scheme |

  Where it meets one of skein's rules itself (a zero output ceiling, a
  schema JSON cannot spell) it gives skein's cause, `output` or `text`.
  The call fails *invalid* with evidence `unsent`, as before, an
  unsupported cause's included. Its report's code is the cause's name,
  which no provider sent, its request id and field empty; its detail is
  `refused before sending: ` and the name. So the run's end, the
  operator's line, the trace and the hold that follows all name the
  cause (jig's `domain/hosts/hub.md`, 3), never one line for every
  cause. A local limit stays the limit it names (above).
- **Unauthorized, exhausted and refused** also go up to the domain,
  which raises the notices the host acts on: unauthorized, *limited* and
  refused (channel.md, section 4; domain/host.md, section 7). From the
  domain up, an exhausted account is *limited*, and text a person reads
  says so.
- **Unsupported is the request's own error,** never the account's: the
  provider does not take a field the request sent, such as an effort or
  a tool's form. It names the field, raises no notice, and is never
  retried unchanged (domain/session.md, section 4).
- **Deadlines measure progress.** The connection component arms them
  (skein's `llm/connection.md`):
  - connecting and the handshake;
  - the head, until the response's first byte, and idleness, the largest
    gap between events, each declared per provider and model (limits.md);
  - the whole call, bounded by the session's remaining time, given per
    call. There is no fixed ceiling per attempt.

  A timeout carries its phase: `Connect`, `Handshake`, `Head`, `Idle` or
  `Whole`. Head and idle timeouts are transient, and the session retries
  them; the whole bound's expiry is the session's time running out, and
  is not retried (domain/session.md, section 4).
- **A call that cannot be served now waits.** A call that finds the
  pool's connections or its memory at capacity waits for room, in order
  of arrival, within its deadline, rather than failing. The pool is
  bounded by the declared conversations and the LLM memory pool, both
  checked against the agent's concurrency at startup (limits.md).
- **Closing.** When its owner closes it, at the run's answer, the
  component refuses new calls; idle connections close at once and busy
  ones when their call ends, and it reports closed once everything below
  it has settled (agent.md, section 6).

## 7. Credentials

- **A call names its grant,** an account and a generation. When the call
  starts, the component reads the grant's value from the table.
- **A call of an LLM with no account names no grant** (charter.md,
  section 2; channel.md, section 6). It starts with no credential, and
  its request carries no credential field (skein's `llm/connection.md`,
  section 4.2). It never reads the table, so it never fails as a grant
  missing.
- **A credential's scheme says how it is sent, and whether its host may
  renew it** (channel.md, section 6). A bearer goes as an
  authorization bearer and a key as its provider's key, as the
  endpoint's dialect sends that scheme (skein's `llm/vocabulary.md`, 1.6). A scheme the
  dialect does not take is a value the agent cannot install (a bearer on
  `anthropic`, which takes a key alone) (channel.md, section 6).
- **A program source is never read here.** Its run makes no call through
  this component (programs.md, section 3).
- **A grant missing or lapsed** fails the call as unauthorized and unsent.
  The session retries it once a refreshed grant has come.
- **In one process,** the host's protocol layer fills the table directly
  (README.md, section 4).

## 8. Limits

- **Derived from declared quantities,** never set by hand (limits.md).
  skein's `Limits::derive` gives the LLM path's byte limits with checked
  arithmetic: the request, the answer, one call's input, strings,
  reasoning, retained tokens, skip caps, the tools, history items and
  output items (skein's `llm/README.md`). smith derives the rest of this
  component's the same way:
  - the tools' schemas' bytes;
  - one rendered result's;
  - a failure's detail.
- **Checked at startup, by name.** A relationship that does not hold
  refuses the configuration and names it: among them, one call's input
  covers the tool payload, and one rendered result covers each tool's
  outcome at its caps, a host's reply, a message and a sub-agent's
  result (limits.md, section 4). The system text is the run's, bounded
  by a window's room (limits-derivation.md, 1.9).
- **Stated to the LLM.** The limits a call can meet are written into the
  tools' descriptions from these effective values (section 3).
- **Receiving and rendering bounds** (programming-model.md, 6.3):
  `completion_bound` bounds the complete translated completion, including
  decoded calls, replay envelopes and block cells; `render_bound` bounds
  one rendered result. Its diagnostic alternatives have their own
  `job_problem_bound` and `size_refusal_bound`, included in the rendering
  bound. Each uses checked arithmetic and names the value it bounds.
  Calls still reserve against the LLM memory pool (section 6); the
  component has no process-wide heap sum.

## 9. What the domain is owed, and what skein owes

- **The domain is owed:**
  - typed completions and failures;
  - decoded calls with typed problems;
  - rendered outcomes;
  - no retries and no timers of its own.
- **skein owes:**
  - its LLM client and dialects (skein's `llm/README.md`): the affinity and its
    per-call headers, `ToolChoice`, an oversized call as a block of its
    own, typed limits and HTTP statuses, Anthropic's cache markers, and
    `Limits::derive`;
  - the public OpenAI Responses dialect (skein's `llm/wire.md`, 1.8) and
    Anthropic's Messages with a key (4.7), the credential's scheme
    (2.6), and the failure classes exhausted, with its reset only where
    the provider gives one, refused and unsupported, naming its field,
    with the provider's error code and request id as evidence (2.5);
  - its JSON tokenizer and writer (skein's `data/json.md`);
  - the LLM connection component (skein's `llm/connection.md`): deadlines
    by phase, waiting at a full pool, and closing for its owner;
  - the fake LLM peer (skein's `testing/fakes/llm.md`).

## 10. The world

The protocol world `tests/protocol-llm` runs the root domain, this
component and skein's client against scripted byte peers, in each dialect.

- **Its stories:**
  - each tool's call decoded from what an LLM writes, malformed, then
    corrected;
  - each dialect's edit format decoded to the same call;
  - an oversized call beside an ordinary one: the completion completes,
    and the LLM is told how to make the call fit;
  - a cut call and an oversized one sent back in the next request as
    calls with an empty input and their errors, which the scripted peer
    accepts as replayable;
  - a compaction whose owed results pass its room, cut with their
    markers, its history unchanged before them;
  - the guard: a request whose new part, as encoded, keeps the last
    prompt within the line, sent; one a byte past it, failed as *context
    too long*, unsent, naming the line; blocks of short lines and of
    escaped bytes measured as they encode, framing included, not as the
    session counts them;
  - a compaction asked with `None` in a conversation asked with `Auto`
    and in one narrowed to `Only`, and the new window's first request
    asked with the conversation's choice, in each dialect;
  - a `shell` call with a yield answered `running`, then `job` calls
    read while it runs, at its end, and with `stop`;
  - the empty path and `.` decoded to the same call, for each path
    field;
  - the request's bytes, the first byte and the largest gap measured
    for the event stream, and deltas given to it only when asked;
  - text and input measures handed over only when independently selected,
    in each dialect; reasoning never handed over; the channel's selection
    excludes sub-agents and compactions without changing event capture;
  - a call cut off, and nesting asked for, each answered as its problem;
  - `finish`'s schema for each form of contract, and a result decoded from
    it;
  - the descriptions, for one directory and for several, stating each
    effective limit and each fact of section 3;
  - a host tool's input passed through;
  - each failure class, with each kind of evidence, a limit naming
    itself and an HTTP failure its status;
  - an exhausted account with a reset and without one, a refused
    account, an unsupported field and an unauthorized credential, each
    with the provider's code and request id, each notice raised once,
    and none for unsupported;
  - a bearer and a key, each sent as its scheme, on each dialect that
    takes it, and a scheme a dialect does not take refused at the
    start;
  - a call of an LLM with no account: it starts with no credential, its
    request carries no credential field, and it never reads the table;
  - replay going back after a resume;
  - a grant refreshed between two calls;
  - each deadline passing, a steady stream outliving any fixed time, and
    the session's time running out once, without a retry;
  - a hung request, on every attempt: one the peer takes and answers
    with nothing, no head and no byte, cut at the model's `head`; one
    whose response gives its head and a first output, then nothing, cut
    at the model's `idle` counted from that output. Each is retried after
    its backoff while the session has retries, and then fails once, as
    *timed out* with its phase, its attempts the session's retries plus
    one, a failure of its model (section 6; domain/session.md, section
    4). The first request of a session opened on a restored history,
    hung the same way, is cut at `head` and retried as any other;
  - a call waiting at a full pool, then served;
  - the affinity on the wire in each dialect, and the same affinity across
    a resume;
  - `Only` rendered where the dialect has it, and `Auto` with a call
    outside the set answered as not run where it does not;
  - multi-byte, invalid and control bytes rendered, and an edit copied
    from a rendered read matching its file;
  - an oversized result cut with its marker;
  - a `wait` answered with its message in one request.
- **Its referee:**
  - one terminal per call;
  - every schema it writes accepted by the scripted peer as JSON Schema;
  - every rendering within its bound;
  - one affinity per conversation, distinct threads for distinct
    conversations;
  - within a window, each request's system text and tools byte-identical
    to the one before, and its history extending the one before, byte
    for byte;
  - one exception, Anthropic's tail marker. skein moves that cache
    marker to the newest message's last eligible block on every request
    (skein's `llm/wire.md`, 1.7), and the provider's cache does not hash the
    marker. So the referee:
    - removes from each request's messages the one marker the dialect
      placed there, exactly the bytes the dialect writes. Since a quote
      inside a JSON string is always escaped, those bytes cannot occur
      in a string's content;
    - compares every other byte;
    - checks apart that the marker sits where the dialect puts it.

    A marker anywhere else, or a second one, fails. The system's marker
    does not move, and is compared with the system text.

All run in virtual time, in milliseconds each, within the focused suite.

## 12. Open questions

- **More providers:** other dialects and local models. They are skein's
  client's to add, and configuration's to name.
- **Reasoning as it streams:** the channel carries its kind, but this
  component hands over no reasoning delta (section 6). Readable reasoning also needs each provider asked for it.
- **MCP tools:** schemas passed through like host tools', once MCP is a
  tool source.
- **Edit formats:** which format each dialect is offered, once measured;
  a patch as a free-form tool needs skein's Responses dialect to offer one.
- **Routing extras:** OpenAI's turn-state token and `reasoning.context`,
  adopted only if a probe shows a material gain; an incremental transport
  over WebSocket is on skein's roadmap.
- **Guidance as system messages:** where a dialect takes system messages
  mid-conversation, whether appended guidance goes there.
- **Anthropic's cache lifetime:** a parent idle while its child runs past
  the lifetime loses its tail's entry; the lifetime is measured again
  with the `cache-reuse/idle-gap` variant (../benchmarks/README.md; skein's `llm/README.md`).
- **A replaced call and preserved thinking:** Anthropic's current models
  check that thinking sent back belongs to an unedited history. A cut or
  oversized call sent back with an empty input changes its turn as the
  model wrote it. Whether the provider then drops that turn's thinking or
  refuses the request is to be captured; a refusal would need the turn
  sent without its thinking.

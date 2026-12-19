Contract: the limits a deployment declares and the names it reads them by: the declared quantities and policy values of an agent's configuration and profile, the relationships checked at startup, the deadlines, and the effective limits' names and units; hosts that write agents' configurations, operators who read refusals, and the event stream's readers depend on it.

# Limits

A deployment declares a few quantities; every other limit is derived from
them, layer by layer, with checked arithmetic, and every relationship
between limits is checked at startup, by name. The derivation itself is
the code's (`smith-agent-profile` and each layer's `Limits`); this
document holds what a deployment writes and reads. The values a product
ships are its presets ([../shell/README.md](../shell/README.md)).

## Declared quantities

### Per endpoint

Declared once for every model an endpoint serves, in the agent's
configuration (agent.md): the largest a charter may name on it,
and what any of them takes. A provider preset supplies known values;
settings override them.

| Quantity | Unit | What it is |
|---|---|---|
| `window` | tokens | the usable input window: the most one prompt may hold, with a completion of `output` beside it |
| `output` | tokens | the most one completion may produce, thinking included: sent where the dialect takes it, what a completion's budget reserves, and what the window above its threshold holds for the answer a compaction carries |
| `reasoning_item` | bytes | the largest opaque reasoning item the model returns for replay |
| `head` | duration | from the request sent to the response's first byte |
| `idle` | duration | the largest gap between two events of a streaming response |

- **The charter carries the effective values.** A host puts a model's
  `window` and `output` in each charter's model entry, at most what the
  configuration declares for its endpoint (charter.md). The agent
  derives its limits from the configuration's, the largest any charter
  may name; the session enforces the charter's.
- **A window is a prompt's, never its output's.** No request's output
  takes room in `window`: the session's check bounds the next prompt,
  and a compaction's summary is its output. Where a provider counts a request's output within its context, a
  model's `window` is declared as that context less `output`.
- **An oversized reasoning item fails by default.** An endpoint's
  declaration may opt into dropping it instead: the completion is kept,
  the item is left out of later requests, and the event stream says so (events.md).

### Per deployment

| Quantity | Unit | What it is |
|---|---|---|
| `charter_models` | count | the most models one charter's LLMs name, main's among them; `run.models` is one less |
| `conversations` | count | the most conversations open at once across a run's tree: main, its sub-agents and compactions; so the most LLM calls in flight |
| `tool_payload` | bytes | the most a tool exchanges in one piece: a `read`'s largest window, a `write`'s content, the arguments of one call |
| `file_bytes` | bytes | the largest file the tools hold whole: a file `read` pages through in windows, and one `edit` loads and stores. It is at least `tool_payload`, so a file can grow past one piece: written once, then extended by edits |
| `calls_per_response` | count | the most tool calls one completion may make, and so the most result blocks the next message holds |
| `jobs` | count | the most jobs one session may hold at once: a job counts from the answer that names it `running` until an answer reports its end, or its session closes |
| render caps | bytes, count | what a tool's output may hold (below) |
| `llm_pool` | bytes | the memory every LLM call in flight shares, sending and receiving |
| `memory` | bytes | declared process memory, carried without a startup fit check |

The render caps, each the default or the ceiling a tool states to the
model:

| Cap | What it bounds |
|---|---|
| `read_window` | a `read`'s window when the call asks for none; the ceiling is `tool_payload` |
| `shell_output` | a command's kept output when the call asks for none |
| `shell_head`, `shell_tail` | the ceiling on a command's kept output, and how it splits between head and tail; a check's output keeps the same tail |
| `search_hits`, `search_bytes` | a search's matches and their bytes |
| `list_entries` | a listing's entries |
| `guide` | a guide kept whole in the system text before it is cut |

### Policy values

Values of a profile that bound no bytes, checked like any. Each has the
name `smith check` and the event stream's header print it under; the product's values are its settings' ([../shell/README.md](../shell/README.md)).

| Name | Unit | What it is |
|---|---|---|
| `max_turns`, `max_spend`, `max_time`, `max_waiting` | count; the host's unit; duration; duration | the most a charter's budget and waiting time may ask for |
| `sections`, `host_tools`, `verdicts`, `items`, `fields` | count | the most of each a charter may hold, at most the charter schema's (charter.md) |
| `inbox` | count | the messages a run holds unread |
| `unacknowledged` | count | the most turns a start's window may ask to hold unacknowledged (channel.md) |
| `compaction_threshold` | fraction | the share of a window at which a session compacts |
| `parallel_tools` | count | the most adjacent reads of one completion that run at once, as one batch; the reads after them wait, in call order, until every call of that batch has answered, and then form the next batch. A session uses the smaller of it and `calls_per_response`. It is from 1 to 8, the most calls a session runs at once |
| `connect`, `handshake` | duration, per endpoint | connecting, and TLS's handshake |
| `connection_keep` | duration, per endpoint | how long an idle connection stays open in a live service; never how the process ends, since the pool closes at the answer |
| `tool_deadline` | duration | a tool call's longest deadline: the most a command's call may ask for, and the most any tool call's deadline may be, a host tool's included |
| `shell_timeout` | duration | a command's deadline when its call asks for none |
| `job_poll` | duration | a `job` call's wait when it asks for none: the default of `wait_seconds` |
| `job_wait` | duration | the longest a `shell` call's yield or a `job` call's wait may be: the ceiling of `yield_seconds` and of `wait_seconds` |
| `check_timeout` | duration | the checks' deadline where the charter names no bound of its own (charter.md), cut at the run's end; a check that ran out of time runs once more at twice its bound; a charter that allows a change keeps at least this much time in its reserve |
| `group_stop` | duration | each of the three steps that stop a command's group (agent.md) |
| `close` | duration | io's close deadline |
| `write_deadline` | duration | the most one write of the event stream may stay in flight before its destination is given up (events.md) |
| `wrap_up` | duration | the most time a sub-agent keeps for its final turn; a child's allowance is the smaller of this and a quarter of its effective time |
| `cancel_grace` | duration | the inline agent's grace for a cancel, before it drops a run; a host's for its spawned agent's cancel, before it terminates the tree; and an agent's own, once its host is gone, before it drops its run |
| `live_interval` | duration | the longest the agent holds live bytes before sending them as a piece (channel.md); the default is 100 ms |
| `exit_grace` | duration | a host's grace for a spawned agent to exit after its answer, above the agent's teardown bound |
| `refresh_lead` | duration | how long before a sign-in record's access token expires the local host refreshes it: skein's OAuth refresh lead, shared by every process on the record |

### Fixed by the vocabulary

A few bounds are the vocabulary's own, sealed by its schemas and the same
in every deployment:

- **a delivery's diagnostic:** the last 512 bytes of the host's
  diagnostic output, with the count of bytes dropped before them;
- **a run's identity:** 16 opaque bytes;
- **a credential:** a grant's value and what travels beside it, such as
  an account's id, within the bound the channel's schema seals for a
  grant (channel.md). Every source the local host lends from
  is read within it, and the request head's limit counts it at that
  bound;
- **an operator's line:** one line on standard error, a failure's
  detail clipped to its first 512 bytes at a character's boundary (agent.md);
- **a piece of live content:** at most 4 KiB of bytes, plus its fixed
  fields (a turn, a retry, a kind, an offset, and for an input the
  call's provider id and tool's name, each within the vocabulary's
  bound), the channel schema's (channel.md);
- **a model's effort:** a name of at most 32 bytes, the charter schema's (charter.md). The list of names a model accepts is its
  declaration, never the vocabulary's;
- **an account's refusal:** the refused notice's code, text of at most
  128 bytes, skein's report bound, left empty past it, never clipped; and its reason, text of at most 512
  bytes, the failure's detail cut at a character's boundary. Both are
  the channel schema's, and a failed run's refused account carries the
  code within the same bound (channel.md);
- **a host's input and answer:** a host tool's input at most 1,048,576
  bytes, the channel's `host_ask_input` and the transcript's `call_input`
  ceilings; its answer at most 262,144 bytes, the most a deployment's
  `tool_payload` can make it. A deployment's receiving limits may be
  smaller.

## Checked at startup

Each relationship has a name. A configuration that breaks one is
refused before the loop starts, and the refusal names the relationship,
the limits on each side and their values (agent.md;
`smith check` in `../shell/README.md`).

skein checks its own as it derives and composes, each refused by its
name: one call's input within the
answer; the output items and strings its rules give; one largest call's
request and receiving reservation within `llm_pool`; at least as many
connections as `conversations`; each demand within its cap; and
Anthropic's output within what its route accepts. smith checks the rest:

| Name | Relationship |
|---|---|
| `derived` | every derived limit fits its type; the first that overflows is named |
| `fresh-window` | for each declared endpoint, a new window at its largest (smith's own part, the host's part, the task as its instruction and one offer, a summary of `output` tokens, and one offer of held-back messages) and one `output` fit within the window at the compaction threshold, counting a byte as a token. The parts are derived so that this holds whenever smith's own part fits the room, for every shipped preset among them; the check refuses a model whose room smith's own part fills |
| `host-part-holds-the-role` | for each declared endpoint, the host's part holds the task role as written, its bytes as the shell's code holds them, not its 4 KiB cap, beside one guide at `guide`, the shell's own start's one directory, so that the product's own default never cuts its guide or makes a start too large for the entrance; a start with more directories shares the rest |
| `compaction-headroom` | for each declared endpoint, the window above its threshold holds one `output` (that of the completion whose results a compaction carries), the summary instruction and a cut result's marker for each of `calls_per_response` results: the line is at or above the threshold, and the compaction the check or the guard calls for always fits, its results cut to what is left; what it leaves is the spare |
| `output-in-window` | each model's `output` is less than its `window` |
| `window-first` | a window's history reaches the compaction threshold before its message, block or byte bound: the line at `TOKEN_BYTES` bytes a token, plus one completion's whole reserve and one batch's results, within the history's bytes, a token counted at `TOKEN_BYTES` bytes. It holds by construction for the session's derivation, and guards it |
| `calls-in-transcript` | a message's blocks, derived from `calls_per_response`, are at least a completion's blocks and within the transcript schema's ceiling |
| `resume-holds-window` | the resume limit holds the most a session holds in one window |
| `turn-in-transcript` | the largest turn fits the transcript schema's ceilings |
| `turn-in-channel` | the largest turn, start and message fit the channel's frame ceilings |
| `render-in-result` | every tool's outcome at its caps, a host's answer, a message and a sub-agent's result (its answer at `run.answer_bytes`, its cut's words and its usage line) render uncut within one rendered result's bound: the cut is a safeguard, never what a cap relies on. A bound held below the derived render bound by any other limit breaks it |
| `read-in-payload` | `read_window` is at most `tool_payload` |
| `payload-in-file` | `tool_payload` is at most `file_bytes` |
| `machine-holds-tools` | the machine's output, file, scan, search and path limits hold the tools', and its processes hold the listings, searches, commands and checks that run at once, and `jobs` for each of `conversations` beside them |
| `environment` | the configured environment's names are valid and distinct |
| `request-head` | a request's head holds a credential at its bound, the affinity's headers and the endpoint's configured headers, none of which is a reserved name |
| `ceilings-in-vocabulary` | the policy ceilings fit the charter's and the channel's schemas |
| `deadlines` | every deadline is positive, `shell_timeout` ≤ `tool_deadline`, so no command's deadline, asked for or not, passes what the session allows one tool call, and `job_poll` ≤ `job_wait` ≤ `tool_deadline`, so no yield or wait does either, the default included |
| `cancel-over-close` | `cancel_grace` is at least twice io's `close`: a cancelled call settles within one `close` against a peer that keeps its connection open, so a grace no longer than `close` drops a run whose cancel would have settled; the second `close` is the margin |

Two more hold across processes, and the side that knows both checks
them:

| Name | Who checks | Relationship |
|---|---|---|
| `grace-over-teardown` | a host that writes its agent's configuration | `exit_grace` exceeds the agent's teardown bound, with a margin, as skein's shell has a supervisor derive its grace (agent.md) |
| `watchdog-over-silence` | the host kit | its no-progress deadline exceeds the longest deadline the run may be silent for between reports: io's short operations and its own steps |

What a run asks for is checked at its entrance, not at startup: an endpoint the configuration does not declare;
each charter model entry's `window` and `output` against its endpoint's
declaration, its room against the one the limits were derived for, and
its window above the threshold against one `output` and
`run.compaction_material`, so that its spare is not negative,
refused as a window or an output above its declaration is (charter.md); the charter's text against the host's part (its directories' guides
take their shares of what it leaves); the budget against the ceilings; and the
reserve against the budget.

## Deadlines

| Deadline | Runs | Its value | On expiry |
|---|---|---|---|
| connect | from the connection's start to its socket connected | the endpoint's | transient |
| handshake | from connected to TLS ready | the endpoint's | transient |
| head | from the request sent to the response's first byte | the model's `head` | transient |
| idle | between two events of the response | the model's `idle` | transient |
| whole | the call | the session's remaining time | not retried: the session's time is up |

- **Progress, not duration.** A response that keeps streaming is never
  cut by a fixed bound. There is no ceiling per attempt.
- **`TimedOut` carries its phase:** `Connect`, `Handshake`, `Head`,
  `Idle` or `Whole`. The session retries by
  phase.
- **A call waiting for the pool** is within its whole bound; past it, it
  fails unsent.
- **Tools and checks** have the domain's deadlines: a host tool's from
  the charter, at most `tool_deadline`; a command's from its call, or
  `shell_timeout`, clamped to `tool_deadline`; the checks' is the
  charter's bound, else `check_timeout`, cut at the run's end, and twice
  that for a check's one retry after it ran out of time.
- **A job keeps its command's deadline,** counted from the command's
  start, whatever its yield. A `shell` call's yield and a `job` call's
  wait bound how long that call waits before it answers, never how long
  the job runs, and are at most `job_wait`.
- **A cancel of jobs settles within the group stop.** A session's close,
  like whatever takes the lease,
  stops the groups of the jobs it cancels together, each in the three
  steps of agent.md, so it waits at most three `group_stop`s
  for them, however many there are.
- **The end of the process** is bounded only by io's close deadlines. After its answer the agent closes its
  components together, its LLM connections, its machine's roots and its
  channel, and then its event stream, after `session.ended` (agent.md): two `close` deadlines in turn, the stream's
  `write_deadline` for its last records, and the moment its cancels take
  to settle, which io's close deadlines already bound and which adds
  nothing to them. That is its **teardown bound**, from which a host
  derives `exit_grace`.
- **An agent whose host is gone** exits within **`orphan_exit`** of the
  loss: the link's `cancel_grace` plus its `exit_grace`, as
  `host_limits` derives both from the agent's own configuration, the
  same derivation its host makes. It is what
  the host would have given the agent from a cancel to its exit: the
  cancel's grace to answer, then the grace to exit. It is derived, never
  configured, its sum checked, an overflow refused as `derived` naming
  `orphan_exit`, and it is an effective limit under that name. The agent drops its run at the cancel's grace at the latest; what
  the drop ends settles within one `close`, as a machine's close stops a
  job (above), and the teardown follows within its bound: together
  `exit_grace` as `host_limits` derives it, the teardown bound plus one
  `close`. The silence that marks a host gone is timed by the link's
  `no_progress`, the figure the host times the run by, derived the same
  way and an effective limit under that name.
- **Jobs add nothing to the teardown bound.** A session's close cancels
  its running jobs and waits for them to settle, and the run answers
  only once its sessions have closed and what was in flight has settled, so the machine holds a running job at its
  close only after a run dropped without an answer. Its close stops each
  such job with io's close of the job's child, the group stop's third
  step, within one `close` (agent.md).

## A limit that fires

- **Typed.** A limit that fires is `Limit { which, bound }`: which limit,
  and its value. The LLM path's kinds are skein's;
  smith's are its own layers' (a session's history, a decoded call, a
  message). An HTTP failure carries its status.
- **Carried whole.** The session keeps it in its failure, the run in its
  answer, the event stream in
  `response.completed` and `run.completed` (events.md), and
  the operator sees it in words: on standard error (agent.md), and in the local host's account of the failure (host.md).
- **Refusals name what they compared.** A startup refusal names the
  relationship. An entrance refusal names the bound and the
  value asked.

## Effective limits

The declared values, the policy values and every derived limit, each
under its name in its unit, are the **effective limits**. The declared
and policy values are named as Declared quantities names them; a derived limit is
named by its layer and its field in that layer's `Limits`, such as
`llm.request` or `session.history_bytes`; the LLM translation's two are
reported as `adapter.tool_bytes` and `adapter.history_bytes`. A value per endpoint or per
model adds them by their configured names, never by a number:
`llm.request[endpoint=openai]`, `declared.head[endpoint=openai,model=gpt-6-luna]`,
so a reader joins them to the names in `conversation.opened`. Sizes are
in bytes or tokens as their names say; durations in whole milliseconds. `smith check` prints them, and the
event stream's header carries them (events.md). Their names
and units are part of the event vocabulary (events.md).
`domain.content_edge_records` caps the root's optional content capture edge
in records, with overflow dropped and counted. Internal run, session,
tools and inline lifecycle facts have no configured allowance and drain
losslessly by count.

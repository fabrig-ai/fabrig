# Programs as backends: running Claude Code

## 1. Running Claude Code

### 1.1 The command

| smith's run | Claude Code |
|---|---|
| the charter's instructions and brief | `--system-prompt-file`, replacing Claude Code's own prompt by default; `--append-system-prompt-file` when `programs.claude_code.keep_program_prompt` is true (below) |
| the main LLM's model and effort | `--model`, `--effort` |
| the main LLM's speed, `fast` | `--settings '{"fastMode": true}'`; nothing at the standard speed (below) |
| host tools, `finish`, `deliver` and `wait` | the agent's own MCP server (1.3), given with `--mcp-config` and `--strict-mcp-config` |
| the result contract | `--json-schema`, the outcome read from `structured_output` when no `finish` was accepted (1.5) |
| policy on each call | `--permission-prompt-tool`, naming the agent's prompt tool (1.4); `--tools`, for the built-in tools the charter grants (1.3) |
| the start's messages, and messages mid-run | user messages on `--input-format stream-json` |
| turns, activity and text as it comes | `--output-format stream-json`, with `--verbose` (which `-p` requires for it) and `--include-partial-messages` |
| failures | `rate_limit_event`, `system/api_retry`, the `result` message, a lost login (1.6) |
| the budget | `--max-turns`, and the agent's own measure and clock (1.7) |
| a cancel | SIGINT, then SIGTERM (1.7) |
| parking and resuming | `--session-id`, derived from the conversation; `--resume` (1.8) |

- **`-p`, never `--bare`,** which reads no subscription's login.
- **`--setting-sources user`,** with the source's configuration
  directory, so that only the settings the agent wrote apply, and no
  settings, hooks or `.mcp.json` servers of the run's workspace.
- **Fast mode** (`charter.md`, section 2): an LLM at the speed `fast`
  starts its program with `--settings '{"fastMode": true}'`, the way
  Claude Code's non-interactive mode takes it, and Claude Code then asks
  for that speed on each of its requests; an LLM with no speed adds
  nothing. Main's program, its summary session's, each child's of that
  LLM (1.10) and a resume start so. Past fast mode's own limit Claude
  Code falls back to the standard speed by itself; its completions are
  then charged as its stream reports them (1.7).
- **The default permission mode,** never `dontAsk`, which turns each
  prompt into a denial, nor `bypassPermissions`.
- **Where it runs:** in main's working directory, the start's first
  directory (../domain/tools.md, section 2), with the run's environment
  (agent.md, section 4) as `programs.md`, 4.2 changes it; a run with no workspace in a
  directory of its own (below).
- **Every run replaces Claude Code's prompt by default:**
  `--system-prompt-file` supplies the charter's instructions and brief,
  with or without a workspace (the person, 2026-11-10: replace by default).
  The program's own guidance on git, commits, tone and tasks conflicts
  with charters and costs context on each request. The agent's program
  declaration (agent.md, section 4) may set
  `programs.claude_code.keep_program_prompt` to `true` to keep the
  program's prompt and append with `--append-system-prompt-file` instead;
  it is `false` when omitted. This launch choice applies to main,
  children, summary sessions and resumes. A workspace run keeps its
  granted built-in tools, MCP server, working directory and slash
  commands. Its summary session (1.8) starts as its run does, with
  summary tools as 1.8 specifies; a resume keeps the run's arguments.
- **A run with no workspace** also passes `--tools ""` whatever its
  charter grants (1.3), and
  `--disable-slash-commands`, in `work`, an empty private directory
  beside the run's own files below, made with them and removed with
  them, which is no repository. By default the program's own prompt, its file
  tools' text, a git status and its commands are absent from what it
  sends: seen on 2.1.312 with no MCP server, a billing line, its SDK's
  line ("You are a Claude agent, built on Anthropic's Claude Agent
  SDK.") and a message of about 0.9 KB naming the directory, the
  platform, the model and the date. A subscription's login takes such a
  request (checked 2026-11-07, 2.1.312). Keeping the program prompt
  changes only the prompt flag; its tools, slash commands and directory
  remain as above.
- **The run's own files for the program,** its instructions, its MCP
  configuration and its outcome's schema, are private files (skein's
  `runtime/io/files.md`, 11) in a directory of the run's own outside its workspace,
  removed when the run ends.
- **Each program's files are its own.** Main's program, its summary
  session's and each child's (1.10) keep their files in a directory of
  their own, under the programs directory's `.runs`, or, where the
  agent's host names a directory of the run's own in
  `SMITH_PROGRAM_FILES` (agent.md, section 3), under that directory
  instead, and open, write and remove them one operation at a time. A
  host that spawns the agent with a reach names one, since granting
  `.runs` would grant every run's files, their MCP configurations'
  secrets among them (`temper/docs/design/domain/worker/reach.md`, section 5).
  On Linux a confined invocation opens the programs directory only when
  it has that per-run parent, and then only as a path anchor, not for
  listing: its reach grants the named source, not its parent. Each operation's answer goes to
  the program that asked for it, never a child's to main, main's to a
  child or one child's to another, in whatever order the agent's file
  component answers a burst of children and main. The agent tells an
  answer's program by the owner its operation named, one of that
  program's own file owners, never by a token of its process's pipes,
  its check's or its server's: those are the io component's, of the
  same form as the owners of the run's own tools, so a tool's file
  answer whose owner equals one goes to the tool, never to a program.
- **An answer not asked for** fails its program's run, never the agent:
  a file answer that reaches a program with none of its operations
  outstanding fails that program's run as a start that fails does
  (1.6), with the detail `smith: a private file answer the program did
  not ask for`; a child's fails its call alone (1.10), and main goes on.
  One that comes once the program is ending is dropped, its run having
  its terminal already.
- **Its version moves on its own:** the agent learns what the program
  offers from `system/init`'s `capabilities`, never from a version
  string.
- **Started to die with its agent.** On Linux the agent starts each
  program process through its own binary, the one the relay runs
  (1.3): `<agent> --program-child <parent> <program> <arguments>…`,
  `<parent>` the agent's process ID in decimal and `<program>` the
  program's path. That mode execs the program with its arguments,
  environment, directory and descriptors unchanged, through skein's
  `exec_dying_with_parent` (skein's `runtime/shell.md`, section 3) with Kill,
  so an agent that aborts takes its program with it at once: nothing
  waits for a graceful stop, and the program's spend ends with the
  agent. A failure of its own prints one line,
  `smith-agent: program child: <why>`, `<why>` naming the program's
  path where the failure is the program's, and exits with a code of its
  own, never 1, which is Claude Code's own *not signed in* (`programs.md`,
  section 3): 127 where the exec finds no program (its path, or a link
  on the way, leads to no file), 126 where the exec fails otherwise
  (execute denied, by a confined run's reach or by the file's mode, among
  them), and 125 for a failure before the exec (malformed arguments, its
  parent changed). The agent hears each as a program that could not
  start (1.6): a status check so ended has *failed*, never *not signed
  in*. Every program process
  the agent starts goes so: its status check (`programs.md`, section 3) and each print
  run, main's, its summary session's and each child's (1.10). The relay,
  which the program starts, ends at the end of its input, when the
  program has gone. Where no parent-death signal exists (macOS), the
  agent starts the program directly, and an abort leaves it running
  until its host's tree is ended (skein's `runtime/shell.md`, section 12).

### 1.2 Isolated

- **No credential variable** reaches the program (`programs.md`, 4.2), so the
  subscription is what pays.
- **No setting of the workspace's:** `--setting-sources user` reads only
  the configuration directory's settings, the agent's. A repository's
  hooks, settings and MCP servers never run.
- **No other MCP server:** `--strict-mcp-config` takes only the agent's.
- **What stays outside the agent's reach** is said in `programs.md`, section 7: managed
  settings, and what a command can read.

### 1.3 The tools

- **Built-in tools for the granted families,** under their own names,
  and no other:

  | Family | Claude Code's tools |
  |---|---|
  | inspect | `Read`, `Glob`, `Grep` |
  | modify | `Write`, `Edit` |
  | shell | `Bash` |

  Claude Code has no built-in that deletes a file but its shell, so
  modify's `remove` (`../domain/tools.md`, section 3) is served by the
  agent's own MCP server (below), answered by the agent as on the
  direct backend, never by granting `Bash`.

  `--tools` names exactly these for the run's granted families, so the
  program's other built-in tools, its sub-agents, web access and task
  lists among them, are absent. A run with no workspace names none,
  `--tools ""`, whatever its families, since it has nothing to read,
  write or run a shell in (1.1). A run with a result contract, which
  asks `--json-schema`, also has the program's `StructuredOutput`: the
  program lists it and the model calls it to give its outcome, which
  comes back as the turn's `structured_output` (1.5); its call is the
  program's own, never one the agent answers or asks about. A
  `system/init` that lists a built-in tool the run did not grant (but
  that one under a contract), or lacks one it granted, fails the start
  (1.6).
- **Every built-in call asks.** The settings the agent writes give each
  of these tools an ask rule (`permissions.ask`, by bare name). Claude
  Code applies deny rules, then ask, then allow, and an ask rule wins
  over allow rules, the permission mode and a hook's allow, so every
  call of a built-in tool reaches the permission prompt, and smith's
  policy (1.4), before it runs.
- **No way of signing in restricted:** the settings never set
  `forceLoginMethod` or `forceLoginOrgUUID`, so Claude Code's own ways
  of signing in, and its own choices among them, stay its own (jig's
  `domain/providers.md`, 3.2).
- **The agent's own MCP server** serves the run's tools: each host tool
  the charter declares, `finish`, and `deliver`, `save` and `wait` when
  granted (../domain/run.md, 5.1), `remove` with modify, and the prompt tool. It is
  a mode of the agent's own binary, which Claude Code starts over
  standard input and output from the MCP configuration, and it relays
  each call to its agent, which answers it as on the direct backend.
  The settings allow its tools by rule, since the run answers them
  itself. Each tool's `inputSchema` is an object schema, with
  `"type": "object"` at its top and no `oneOf`, `allOf` or `anyOf`
  beside it: MCP asks the first, and
  Claude Code drops every tool of a server one of whose schemas lacks
  it; the provider's API refuses the second. A choice of alternatives
  goes in one property, `outcome`, required, which holds the `oneOf`,
  and the agent unwraps it; a host tool whose declared schema has a
  top-level combinator is refused at the server's start, naming it. Claude Code shows
  them to its model under its MCP prefix; the agent tells their calls
  under smith's names.
- **Both eras of MCP, on one connection:** the server serves
  2026-07-28, the modern revision, beside the four legacy ones,
  2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05, through skein's
  MCP layer, which routes each message to its era; the relay, the
  tools, the prompt tool and the schema rule above stay smith's. A
  request whose `_meta` names 2026-07-28 is answered on its own, with
  no session: `server/discover` gives that version and the tools
  capability. An `initialize` settles a legacy revision for the
  connection, the one offered where it is served, else 2025-11-25;
  before it, a request without that `_meta` is refused but `ping`, and
  so is a second `initialize`. What each message is answered, the
  refusals' codes and words, batches at 2025-03-26 and cancels are the
  layer's (`skein/docs/design/net/mcp.md`, 4 to 10); smith answers only
  its tools' calls, and a call to one of its tools whose arguments it
  cannot read, the prompt tool's included, is that tool's error, never
  a refusal, as the layer's 8 has it. The layer's bounds are smith's
  limits: a line within the agent's message bound, an answer within its
  answer bound, calls in flight and a batch's members within its calls
  bound, an id within 64 bytes, a name or version within 128, JSON
  nested at most 64 deep. The server names itself `smith`, at the
  agent's version, gives no instructions, and lets a client keep its
  discovery and its list for five minutes (`ttlMs` 300000, private):
  the list never changes while a server lives, and a short time bounds
  what a client keeps across runs.
  Claude Code's v2 runtime, which a session takes from 2.1.232 where it
  fetches feature flags and by default from 2.1.274, asks a stdio
  server `server/discover` first and speaks 2026-07-28 where it is
  answered; otherwise, on the v1 runtime, or with
  `MCP_PROTOCOL_NEGOTIATION=legacy` in the run's environment, it opens
  with `initialize`. So runs move to 2026-07-28 with nothing changed in
  how the agent starts the program, and legacy stays served for as long
  as a program speaks it.
- **A call the program gives up** (`notifications/cancelled`), a host
  tool's or the prompt tool's, frees its slot, and the server tells the
  agent a cancel naming it: it settles the call with the layer at once,
  since the layer holds a cancelled call's slot until its server
  answers (`skein/docs/design/net/mcp.md`, 9), then tells the agent. The
  stream's end tells no cancel: the server's end settles its calls. The agent drops the call: it never answers
  it nor matches it to a later call, and a host tool already running
  ends as it would, its answer unsent. Nothing is sent for a cancelled
  call; a cancel naming no call in flight, a second one, or one after
  the answer, is dropped. The server reads every line whatever its
  calls in flight, so a cancel or the stream's end is never held behind
  a full table: a call past the bound is answered at once as the tool's
  error, naming the bound, and reading waits only for room for the
  answers it owes.
- **The prompt tool's name is reserved:** a host tool may not take it,
  as it may take no name of smith's (../domain/run.md, 5.1).

### 1.4 The permission prompt

- **Each built-in call** reaches the prompt tool with its tool's name
  and input, and the agent answers allow, with the input unchanged, or
  deny, with a message for the model.
- **Allowed** when the tool is one the run granted and each path it
  names is one a workspace tool may use (../domain/tools.md, section 4):
  `Read`'s, `Write`'s and `Edit`'s file, and `Glob`'s and `Grep`'s path,
  resolved against the working directory, within the start's
  directories, outside every `.git` directory, and writable as the start
  says for `Write` and `Edit`. A path is judged by its names alone,
  reading nothing, so a symbolic link within the directories that leads
  out of them is allowed: containment, where the host has it, bounds
  where it leads (`programs.md`, section 7).
- **After the path check,** an allowed `Read`, `Write` or `Edit` takes
  the agent's version snapshot as ../domain/tools.md, section 10 says:
  before allowing a whole `Read`, and after a `Write` or `Edit` result,
  before it is told.
- **Denied otherwise,** with the rule it broke in words, as a workspace
  tool's invalid call is answered (../domain/tools.md, section 4), so the
  model may try again otherwise.
- **`Bash`** is allowed as the shell family is. Its command is not
  parsed, so not confined to the workspace's paths: containment, where
  the host has it, bounds it (agent.md, section 3; `programs.md`, section 7).
  Its input's `run_in_background`, `description` and `timeout`, and its
  command's first line, are read to know a background command (1.12),
  never to judge the call.
- **The host sees each call** as a direct backend's: its turn tells it
  with its name and input, and its result, and the event stream records
  it (events.md, 3.6).
- **The prompt tool's input and answer** are Claude Code's, and not
  documented by it: the agent reads the call's tool name and input from
  it, and answers in the shape the live suite checks against the real
  program (`programs.md`, section 8).

### 1.5 Its stream, told as smith's

- **`system/init`** is checked before the first message: its tools are
  those 1.3 gives but the permission prompt's (1.4), which the program
  calls and does not list, its MCP servers only the agent's, connected,
  and its `capabilities` what the run needs; otherwise the start fails
  (1.6). A later `system/init`, which the program sends again at each
  user message after the first, is checked the same way, and a change
  in it fails the run as a start's would.
- **`system/status`,** which the program sends before a completion, is
  a notice of its state, told as nothing: not a turn, not a failure. So
  is `system/thinking_tokens`, and so is any `system` subtype the agent
  does not know: the program adds notices between versions, and a new
  one never fails a person's run. A subtype the agent knows whose
  meaning it can no longer read (`init` without what 1.3 needs) still
  fails it. `system/task_notification` is read for a background
  command's end (1.12), and is no turn either; one that does not read,
  or names no command the run knows, is a notice.
  A notice before the first init, fresh or resumed, is skipped
  without moving the startup deadline. Before a valid init, a failed
  result can end the attempt as in 1.6. Assistant messages, successful
  results, tool records and other conversation records require a valid init.
- **An unknown top-level `type`** in a well-formed record is also a
  notice, skipped without changing conversation state. It does not end
  a turn, discard an outstanding call or result, or advance a completion.
  Records still pass the stream's decoding and receiving limits; a missing
  or non-string `type`, or an invalid record of a known type, still fails
  as 1.6 says.
- **Each assistant message is a completion,** told as a turn of main's
  conversation (transcript.md, section 2): its text and calls in
  position, its usage as the program reported it, and the run's spend.
  The program may send one message as several assistant records, one
  per content block, under one message id: they are one completion, its
  blocks in order and its usage counted once. A framed message waits for
  `message_stop` and all its announced assistant blocks; a boundary before
  either is a program failure.
  A built-in tool's call is a call with its name and input as the model
  wrote them, and its result is text the program wrote. The program's
  opaque blocks, its thinking and their signatures, are not kept: no
  other backend takes them.
- **Partial messages** feed the event stream's content as it comes
  (events.md, 3.5), and nothing else: its text, where the run asks for
  text, and, where it asks for input, each tool call's start
  (`content_block_start` of a `tool_use`: its id and name) and its
  input (`input_json_delta`), as the API's backend gives them
  (`channel.md`, 4, *A piece of live content*), the call named as its
  completion names it.
- **The outcome, one path:** a run with a result contract gives its
  outcome through the program's `StructuredOutput` alone (1.3), the
  outcome `--json-schema` asked for, its failure form included. The
  schema is the contract wrapped as 1.3 says: an object whose one
  required property, `outcome`, holds the contract's alternatives. The
  turn's `structured_output.outcome`, taken as a `finish` call's input and
  judged by the same contract, ends the run as an accepted `finish`
  does on the direct backend (../domain/run.md, 7.2), the agent closing
  the program's input. A complete message holding `StructuredOutput` keeps
  its position when another message starts before the turn's `result`.
  It waits within the bounded completion backlog until that result supplies
  the finish input, which replaces the call in its block position in that
  same completion. No extra completion is synthesized for that call.
  The backlog holds four completions while an assistant message is open.
  The final result can close that message behind all four before resolving
  the outcome. Ordinary message boundaries retain the four-completion bound.
  Following messages retain their own blocks and single-counted usage,
  and cannot pass the held outcome. If the model calls `StructuredOutput`
  more than once before the result, that result supplies one `finish`
  at the last call's position across the held completions. Earlier
  structured calls are omitted; each completion retains its other blocks
  in order and its usage. Every received block still counts against its
  message's receiving limits. The agent cannot refuse an extra call as a
  tool error: these calls are the program's own and never reach its
  permission prompt (1.3). Such a run is not offered `finish` over MCP, so
  the model has one way to end, never two. A run with no result
  contract, such as an Open run's, is offered `finish` over MCP as on
  the direct backend. A turn with neither is a model that named no
  tool, nudged as on the direct backend, and failed *malformed* past its
  nudges (../domain/run.md, section 9).

### 1.6 Failures and notices

- **Every `rate_limit_event` reports a usage window,** whatever its
  status: the agent sends the usage notice for the run's account
  (channel.md, section 4), its window read from `rate_limit_info`:
  - the label, `rateLimitType` as given (`five_hour`, `seven_day`,
    `seven_day_opus`), 1 to 32 printable ASCII bytes; an event without
    one reports no window;
  - the length: 5 hours for `five_hour`, 7 days for a label that begins
    `seven_day`, none for any other;
  - the state, from `status`: `allowed` open, `allowed_warning` warned,
    `rejected` limited; any other status reports no window;
  - the reset, `resetsAt`, the provider's wall time in Unix seconds, as
    given, or none;
  - the share used, `utilization`, a fraction of 1 in plain decimal
    (`0.28`), read to basis points with digits past the fourth decimal
    dropped; none where it is absent, in another form or past 1.

  It reports each event, equal to the last or not: the core keeps what
  changes (jig's `domain/accounts-lists.md`, 1). A rejected event's window goes
  before its limit, which stays as below.
- **A usage limit** shows as a `rate_limit_event` whose
  `rate_limit_info.status` is `rejected`, with its
  `rate_limit_info.resetsAt`, in Unix seconds, when given, or as the
  final `result`'s `api_error_status`. The account is *limited*: the agent
  sends the limited notice, with the reset only when given (channel.md,
  section 4), and the run ends failed for its account (../domain/run.md,
  section 9). It is never retried, and never moved to another source.
- **A login lost,** mid-run or at the start's check (`programs.md`, section 3), not
  signed in or signed in otherwise, is *unauthorized*: the agent sends
  the unauthorized notice, and the run ends failed for its account,
  since no new grant of a program source helps. Its host tells the
  person the host and the command to run there.
- **`system/api_retry`** is the program's own retry, told as the event
  stream's (events.md, 3.5): the program, not the session, retries.
- **Any other error the `result` reports** (`is_error`, with its
  `api_error_status`, `terminal_reason`, `result` and `errors`) fails
  the call as its model's, classed by its status:

  | `api_error_status` | Failure |
  |---|---|
  | 403 whose error text holds the provider's own error | *invalid* |
  | 403 whose does not (an edge's or a proxy's page, or no text) | *unavailable* |
  | 529 | *overloaded* |
  | any other 5xx | *unavailable* |
  | any other, or none | *invalid* |

  The provider's own error is a JSON object whose `error` member is an
  object, as Anthropic's `{"type":"error","error":{"type":"permission_error",…}}`,
  found in the `result` text or in one of the `errors`; the backend reads
  that text only to class the failure, and keeps none of it beyond the
  failure's detail. The evidence is *unsent*: the program made the call,
  not smith, and no completion came. The status goes in the failure's
  report (`Report::status`), never in its evidence, so a host can name it
  (../domain/run.md, section 9): a 403 from an edge is
  *unavailable, status 403, unsent*. An unavailable or overloaded call
  restarts the program and is retried as the session retries any
  transient failure (../domain/session.md, section 4), the window's first
  call resuming the program's session (1.8); past those retries the run
  fails with it, for its host to retry as an outage.
  A result with `is_error: true` before the first `system/init` takes the
  same classification, including login and usage limits. Its operator
  detail names the startup phase. It settles the attempt as a failure
  without admitting the program or advancing the conversation.
  On a resume, a local execution error that reports the requested
  session missing in its first error entry counts as a gone session
  (1.8), even if stderr and child exit have yet to arrive. The operator
  detail carries neither the program's error text nor the session ID.
- **A start that fails,** the program missing, a check that failed, no
  `system/init` within the start's deadline, or one that lacks what the
  run needs or lists a built-in tool not granted, fails the run as its
  program's, naming the program, with its detail, and no notice. A
  status check the program could not run for (1.1) says why in smith's
  words, naming the program's configured path, with the program
  child's line as its detail: exit 127 is
  `smith: the program is missing: <path>`, exit 126
  `smith: the program can't run: <path> is denied execute, by the run's reach or its mode`,
  and exit 125, or a status process that never spawned,
  `smith: the program could not start: <path>`. Only the status's own
  answer, *not signed in* or *signed in otherwise* (`programs.md`,
  section 3), fails it as a sign-in.
- **A program that started without smith's tools,** a `system/init`,
  the first or a later one (1.5), that is otherwise well formed but does
  not list the agent's MCP server connected with its tools, fails the
  run *untooled*: `llm::Failure::Untooled`, never retried in the
  session, which the run answers as its own fault `Untooled`, naming the
  program, with no notice (../domain/run.md, section 9). The operator
  detail says the program started without smith's tools and distinguishes
  a missing server, a server not connected, an unexpected server set,
  missing tools and unexpected or repeated MCP tool names. It includes
  no names, statuses or other values supplied by the program. This
  fault says nothing of the run: the program on that host came up
  without what the agent gave it, and its host may run the task
  elsewhere (jig's `domain/hosts/hub.md`, 3). A malformed startup
  record, an init that lists a built-in not granted or lacks one, and a
  summary program's init that offers tools stay program failures, as
  above. For a built-in tool, the detail can name a tool in the agent's
  own policy, not an unknown name from the program.
- **A program that exits** before its `result`, or whose stream does not
  decode, fails the run the same way, with its exit and its standard
  error's tail.
- **A decoded record that is refused** names its record category and
  the failed operation in bounded operator detail. Malformed fields,
  unsupported content within known records, incomplete message boundaries,
  receiving limits, retained-reply exhaustion and completion backlog remain
  distinct. A limit names the measured value and the configured bound in its own
  unit; neither record payloads nor private names are included. The
  completion backlog is an invalid completion; the other stream
  rejections fail as the program's. The owning service keeps this detail
  on its operator path, without adding it to a review's reason sentence.

### 1.7 The budget, the clock and a cancel

- **Spend is the agent's measure:** each completion's usage, as its
  assistant message reports it, priced at the charter's prices for the
  main model (../domain/session.md, section 6), by the speed that usage
  names (`speed`, `fast` or `standard`, where it names one) as an API's
  completion is: none named, on an LLM at `fast`, is charged at `fast`. Claude Code's own
  estimate, `total_cost_usd`, is in dollars, not the host's unit, and is
  neither used nor given as `--max-budget-usd`.
- **No completion is reserved before it is made,** since the program
  makes it. The run's reserve, at least one of main's completions at its
  most (../domain/budget.md, 1), takes a completion that passes the ordinary
  pool, and its overrun is recorded as spend.
- **The wind-down:** when the ordinary pool is spent in any part, the
  agent ends the program's turn with an interrupt (1.9) and sends one
  user message,
  the run's note that the budget is spent and to finish now
  (../domain/budget.md, 1). From then on the agent refuses every call but
  `finish`, granted `deliver` and `wait`, and host tools declared for the reserve:
  a built-in's at its permission
  prompt (1.4), and its own server's tools' as it answers them, each
  answered as not run, naming the calls allowed, as a call outside a
  completion's tool choice is (../domain/session.md, section 5). Main then
  has the reserve's turns and time; a program that has not finished
  within them, or whose spend passes the budget, is stopped as a cancel
  is, and the run fails for its budget.
- **Turns:** each completion counts as a turn, as on the direct backend,
  and `--max-turns` is the charter's turns, a guard behind the agent's
  own count.
- **Wall time** is the agent's clock: at the run's time the program is
  stopped as a cancel is.
- **A cancel:** SIGINT, which ends the program's turn, then, past a
  grace from the agent's limits, SIGTERM, on which the program exits
  143. The agent's tree holds anything left (`programs.md`, section 2).

### 1.8 Parking, resuming and carrying over

- **The program's session** is named by `--session-id`, a UUID derived
  from the run's identity, main's thread and the window's first message
  (../domain/session.md, section 2), so that a later activation finds it
  and a new window gets a session of its own. Claude Code keeps it in
  the source's configuration directory. A window's first call retried
  after the program took its user message resumes that session rather
  than naming it again.
- **Parking:** when the run parks (../domain/run-messages.md, section 1), the agent
  ends the program after its turn by closing its input, and answers
  parked. A turn held on `wait` has no end of its own: the agent stops
  the program as a cancel does (1.7). The program's session stays.
- **Resuming on the same source and host:** when the transcript's
  opening turn names this backend and account (transcript.md, section 2)
  and the configuration directory holds the program's session, the
  program starts with `--resume` and that session, and the start's
  messages, and the answers the transcript lacks, go in as user
  messages. A restored activation's first user message also carries its
  current system text: the instructions, freshly prepared brief sections
  and activation budget, marked as superseding their earlier versions
  while keeping the conversation history. This refresh is explicit in
  the input, alongside the system file supplied at launch; resuming does
  not rely on the program replacing saved context from that file. The
  refresh and tail share the escaped input byte ceiling and, when
  captured, the prompt observation. A retry after the same invocation's
  input was recorded sends only the tail; messages within a live
  activation keep their existing context.
- **Otherwise the conversation is carried over:** a transcript whose
  window ran on another backend, account or program source, or whose
  program session is gone, on another host or removed, opens a new
  window from smith's transcript, compacted first (transcript.md,
  section 4; ../domain/session-context.md, 1.2). On a program backend the
  compaction runs as a program session of its own with no tools, and
  the window turn's messages open the program's new session as its
  first user message. Whether a host offers a window from another
  backend at all is its own decision (../domain/run-messages.md, section 1). jig's
  engine never does: it starts the run fresh.
- **A conversation its host does not keep,** such as the product's
  `--ephemeral` chat, resumes its program session only while it lasts:
  no later conversation derives the same session id, so the session is
  never resumed after it, and it stays in the configuration directory as
  the program keeps its sessions (`programs.md`, section 9).

### 1.9 Open runs

A conversation, such as a person's chat: ../domain/run.md's `Mode::Open`,
whose text replies wait and whose activation parks, on a program. The
adapter tells the run's domain what the program said, a turn ended with
its text and its `result`, an interrupted turn ended; the domain decides
the reply, the waiting, the parking and the wind-down, as on the direct
backend (../domain/run-messages.md, section 1, and ../domain/run.md, section 7.2, and ../domain/budget.md, section 1).

- **Launched as 1.1 says,** but with no result contract: no
  `--json-schema`, and of the run's own tools only `wait`, since Open
  is granted the wait and never `finish` or `deliver` (../domain/run.md,
  section 1).
- **A reply is a turn's text.** A program turn that ends, with its
  `result`, its last assistant message holding nonempty text and no
  call, is main's text reply (../domain/run-messages.md, section 1): the agent
  tells the turn, then the run waits with its fence and listens for the
  charter's waiting interval. The program stays, its input open.
- **A message while it listens** goes in as a user message on the
  program's input, and the program's next turn answers it, in the same
  process and session. Messages queued before the reply are offered as
  the direct backend offers them, in order, at most one offer's worth.
  The program keeps the conversation itself: of what the domain offers,
  only the messages after the program's last assistant turn go in, and
  a host's words are bounded by the input's ceiling, not a tool
  reply's.
- **Parking:** past the waiting interval, the agent closes the
  program's input and the program exits after the turn it has ended;
  the run parks, its session kept (1.8). A turn held on `wait` is ended
  with an interrupt first, below.
- **A turn that ends with no text,** and no call left unanswered, is an
  unsuccessful end, nudged as on the direct backend (../domain/run.md,
  7.2).
- **An interrupt is a control request,** never a signal: the agent
  writes `{"type": "control_request", "request": {"subtype":
  "interrupt"}}` on the program's input, which ends the turn and keeps
  the process, so a next user message is answered. SIGINT ends the
  program's turn and its process with it, so it is a cancel's alone
  (1.7).
- **An interrupt is the agent's, and says so.** Claude Code records
  an interrupted turn as the user's (`[Request interrupted by user]`),
  which a model reads as its person stopping it. The next user message
  after an interrupt of the agent's opens with one line saying the agent
  paused the turn and why: the run parked and resumed, or the finishing
  note; so the model never believes the person stopped it.
- **An interrupted turn is expected.** A turn the agent ends with an
  interrupt, to park while it is held on `wait` or to wind down, ends with
  a `result` the agent asked for, never 1.6's error: the calls it left
  unanswered are answered as not run, and the next user message, if
  any, follows.
- **The wind-down,** the budget spent or the host's finish request
  (../domain/budget.md, 1): the agent ends the program's turn with an
  interrupt, sends the run's note as its next user message, and refuses every call
  from then on (1.7). The domain says when main yields for the note,
  so that a reply crossing the note is told from the one after it: the
  text of the turn that follows the yield, at its `result`, is the last
  reply, and the run parks; a program that has not replied within the
  reserve is stopped as a cancel is.
- **The fake program** plays it (`programs.md`, section 8): several turns on one
  input, a `result` each, until its input closes.
- **A Finite run in conversation** (../domain/run-messages.md, 1) is
  launched as a Finite run is, with its result contract and its tools,
  `finish`, `deliver`, `save` and `wait` among them, and converses as
  this section says: a turn ending with nonempty text and no call is a
  reply, which listens and parks the program as an Open run's does, never
  nudged; its wind-down's last reply parks. A `finish` ends it as a
  Finite run's does. Its children take `inspect` alone, as every program
  child does (1.10).

### 1.10 Sub-agents

A survey is a question asked side by side with others, each answered
with its report: smith's `sub_agent` (../domain/run.md, 5.3) on a program
backend.

- **Served by the agent's own server.** When the charter grants the
  sub-agents family, the agent's MCP server (1.3) lists `sub_agent`
  beside the run's other tools, its `inputSchema` the direct backend's
  with `tools` narrowed to `inspect`, and the run answers each call as
  on the direct backend: it opens a child, and the child's answer is
  the call's result.
- **Inspect only.** A child on a program backend is granted inspect
  alone, so none holds the run's lease (../domain/run.md, 5.3) and none
  writes beside the program's own calls. A call that asks for modify or
  shell is answered invalid, naming its `tools` field, as any value its
  schema does not allow is, and no child opens.
- **Side by side.** The program may ask one message's calls one at a
  time; the run answers them as the message's calls, as on the direct
  backend, opening its inspect-only children together, so they run side
  by side whatever order the program asks them in, and each result
  goes back as the program asks for it.
- **Each child a program of its own** when its LLM's account is
  granted the program source, as main's is (`programs.md`, section 3): a second
  program process, the agent's child, started for the child's
  conversation and ended with it, and checked first as main's is
  (`programs.md`, section 3). It is started as 1.1 says, with what differs:

  | The child's | Claude Code |
  |---|---|
  | brief, with `## Your share` (../domain/run.md, 5.3) | `--system-prompt-file` by default, or `--append-system-prompt-file` when keeping the program prompt (1.1), in a private directory of its own |
  | LLM, the one the call names or main's | `--model`, `--effort`, and fast mode's `--settings` for an LLM at `fast` (1.1) |
  | inspect | `--tools Read,Glob,Grep`, each call asking at the prompt (1.4) |
  | served tools: none | the agent's server for it lists the prompt tool alone: no host tool, no `finish`, `deliver`, `wait` or `remove`, and no `sub_agent`, since a child opens no children |
  | no result contract | no `--json-schema`: its answer is its last text |
  | session | `--session-id` derived as 1.8 says from its own conversation and activation, never resumed |

  The child's initial user message includes the activation number, rendered
  in bounded decimal text. A later activation may reuse a child ordinal
  (../domain/run.md, section 13), but its first message differs, so its
  program session is fresh. Main keeps its first message and resumes as
  1.8 says.

  Its stream is told as its conversation's, as main's is (1.5): its
  `system/init` checked, each assistant message a completion of the
  child's priced at its LLM's prices, its built-in calls judged at the
  prompt as main's (1.4). The child shares main's configuration
  directory, each program with a session of its own. The agent sets
  aside a program's io for each of a run's `conversations`
  (limits.md, 2.2), so every child the run may open can run on a
  program of its own.
- **A child on a credential,** an LLM whose endpoint names no program,
  runs on the direct backend with that credential, as on a direct main;
  a program source is never granted for a child's account alone
  (`programs.md`, section 2).
- **Its share, as the direct backend's.** Its turns are the agent's
  count of its completions, its time the agent's clock, and its spend
  counted against the run's one budget through its call's result. Its
  final turn (../domain/run.md, 5.3) is given as main's wind-down is
  (1.7): the agent ends the child's program turn with an interrupt,
  its calls left unanswered answered as not run, and sends the
  final-turn note as its next user message, opening with the line 1.9
  gives; from then on every call it makes is refused at the prompt as
  not run. The text of the turn that follows is its answer, given with
  `stop: budget`. `--max-turns` is the charter's turns, a guard behind
  the agent's count.
- **Its end.** Its answer is the text of its last assistant message at
  its turn's `result`; the run gives it to its parent as on the direct
  backend, cut to its answer cap and with the run's usage line. Its
  conversation then ends, and the agent closes the program's input; a
  program that has not exited within the agent's grace is stopped as a
  cancel is (1.7), and its private files are removed. A child closed
  early, its call withdrawn at its deadline, the run winding down or
  cancelled, is stopped as a cancel is, and returns unanswered as on
  the direct backend (../domain/budget.md, 1).
- **Its failures are its call's.** A child whose program cannot start,
  exits before its answer or sends what does not decode (1.6) fails as
  a direct child whose completion fails does, and its call is answered
  failed; main goes on. A usage limit or a lost login on its account is
  told as 1.6 says, the notice sent for its account.

### 1.11 The usage read

- **When its host asks,** for a program source, with the check's
  deadline (host.md, section 2). It is no run: no turn, budget, slot or
  model call.
- **The command,** in the source's environment (`programs.md`, 4.2) with `TZ=UTC` set,
  so that it words its resets in UTC, started as a status check is (1.1):
  `claude -p /usage --output-format json --setting-sources user --tools
  ""`. `/usage` is Claude Code's own local command (`"local_command":
  "usage"`, `"num_turns": 0`): it prints the subscription's windows and
  calls no model.
- **Its answer** is the JSON `result`, `is_error` false, whose `result`
  text is read line by line, one window to a line, as Claude Code
  2.1.312 prints it:

  ```text
  Current session: 16% used · resets Nov 19, 4:30am (UTC)
  Current week (all models): 60% used · resets Nov 23, 5am (UTC)
  Current week (Fable): 8% used · resets Nov 23, 4:59am (UTC)
  ```

  - *Its label:* a line that begins `Current session` is `five_hour`;
    `Current week (all models)` is `seven_day`; any other `Current week (`
    is `seven_day_` and the first word inside the parenthesis in lower
    case (`seven_day_fable`). Lines before the first window are passed
    over, and the first blank line after it ends the windows: what
    follows (the machine's sessions) is not read.
  - *Its share:* the `N% used` on its line, N a whole or decimal percent;
    a window line with none is not reported. A share of 100% is limited,
    any other open; the length is as 1.6 gives.
  - *Its reset:* the words after `resets ` on its line, `Mon D, H:MMam
    (UTC)` or `Mon D, Ham (UTC)`, `am` or `pm` on a 12-hour clock, read in
    UTC. They name no year: the year is the one, of the host's wall time's
    year and the years either side, that puts the reset nearest the
    host's wall time when it asked. A reset in another zone, or words that
    don't read, give no reset, the share still read.
  - At most 8 windows. A text with no window line, as a key's or an
    error's, does not read.
- **It fails** not signed in where the check's inspection finds no
  login; missing, deadline or exited as a check does, with the detail;
  unreadable where the answer does not read or names no window; and
  *spent* where the result's `usage` names a token or `total_cost_usd`
  is above zero, a model call the read must never make (jig's
  `domain/accounts-lists.md`, 1 asks no more of that account).
- **The form is Claude Code's,** recorded nowhere: 9, *The usage
  command*.

### 1.12 Background commands

The request of 2026-12-05: a chat's agent ran its tests in the
background, then called `wait` to wait on them; the call parked the
run, which ended the program, and the tests with it, before anything
was delivered. The program's background commands are its own (1.4;
../domain/tools.md, section 10), but the run knows which still run, so
that main never parks into stopping one unknowingly.

- **A background command** is a granted `Bash` call of main's whose
  input sets `run_in_background` true and whose result is not an error:
  the program goes on running it, as its child, after telling its
  result.
  - *Its words:* the input's `description`, else its command's first
    line, cut at a character to 256 bytes, for the refusal; the
    channel tells its `description` alone, none without one
    (channel.md, section 4, *A background command*).
  - *Its id:* the program's, the `backgroundTaskId` of the result
    record's `tool_use_result`; a result with none gives it no id.
- **Running until the program says it ended:** a `system` record of
  subtype `task_notification` whose `task_id` is a running command's id
  ends that command, whatever its `status` (completed, failed or
  stopped). One with no id, or whose end never comes, ends once its time
  has passed from its result: the input's `timeout`, else 30 minutes,
  so that a missed end holds main for a bounded time at most. The agent
  never reads the command's output file or process for it.
- **Held work.** While main has one running, its ordinary `wait` and
  its text reply are refused as a held job's are
  (../domain/run-messages.md, 1, *Before going idle*): parking ends the
  program, and the command with it. The refusal names the command by its
  words and says to wait on it with a foreground `Bash` call that
  returns once it has ended, or to stop it first where it is no longer
  wanted. The wind-down's parking is not held (the same section).
- **Told to the host** as a job is: its start, once its result is told,
  and its end, on the channel (channel.md, section 4, `background`); and
  each still running when the run ends, in the answer, as cut short.
- **The records read are Claude Code's,** as 2.1.312 writes them and
  recorded nowhere: the fake program writes them as this section says,
  and the live suite pins them against the real program (`programs.md`,
  section 8) with a story whose agent starts a short command in the
  background, is refused `wait`, waits on it and then parks.

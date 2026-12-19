Contract: what `temper ctl` publishes beyond its generated reference pages and the page `ctl` (a call's forms, its results in text and JSON, its exit statuses and lines, request keys, waits and cut pages); agents, scripts and QA's passes that call ctl and read its output or exit status depend on it.

# `temper ctl`: the published surface

Each tool's usage, arguments, types, bounds, conditions, result line,
JSON record name, keyedness and notes are its reference page,
`ctl-GROUP` under `temper/crates/temper-docs/help/reference/`, rendered
from ctl's table and checked against it byte for byte. The page `ctl`,
[`ctl.md`](../../../../crates/temper-docs/help/ctl.md), states the call,
the exits, keys, kept requests, waits, secrets, links, JSON and `--call`,
MCP's setup and the limits, in the words an agent reads first. This
document doesn't restate them; what follows is what both leave out.
How `temper` and `temper-box` reach `ctl` is the
[command lines](../../cli/README.md)' area. The MCP server is
[`mcp.md`](mcp.md).

## A call

```
temper ctl DIRECTORY GROUP VERB [ARGUMENT...] [--json]
temper ctl DIRECTORY me | inbox | sign-in | sign-out | link | pending [ARGUMENT...] [--json]
temper ctl DIRECTORY --call FILE [--json]
temper ctl DIRECTORY mcp [--wait-most DURATION]
temper ctl help [GROUP [VERB]]
temper ctl skill [--for PROGRAM | --out DIR]
```

- **DIRECTORY stays explicit,** first, in every call: an unattended
  agent never acts on a deployment it did not name. `help` and `skill`
  name none: a first word `help` or `skill` is that command, so a
  DIRECTORY of either name is given as `./help` or `./skill`.
- **A Box-bound DIRECTORY,** made by `temper box connect`, refuses MCP,
  asked links and manual sign-in; the file and recovery rules below are
  the unbound form.
- **A DIRECTORY the call cannot use** ends it, exit 1, with one line
  naming what failed: `DIRECTORY does not exist`; `DIRECTORY is not
  private` (or its `address` or `token`); `DIRECTORY is not signed in`,
  with no `address`, no `token` or a zero-byte one; `DIRECTORY is busy
  with another call`; otherwise the step and the error,
  `DIRECTORY could not be read: STEP: ERROR`, or `DIRECTORY could not
  be written: STEP: ERROR` when `sign-in` writes it. ERROR is the file
  layer's error by its name (`NotFound`, `Permission`, ...), `too large`
  past the file's bound, or `unexpected answer`. Only `sign-in` creates
  DIRECTORY.
- **A FILE the call reads** that cannot be read ends it the same way,
  naming the file and the error: `FILE could not be read: ERROR` for
  `sign-in`'s link and `--call`'s call, `text file could not be read:
  ERROR` for a text file, `key file could not be read: ERROR` for a key
  file, `record file` for `account import`'s. A DIRECTORY failure is
  never printed as a FILE's, nor a FILE's as DIRECTORY's.
- **`--call` passes content, not a path.** A content argument is a JSON
  string of the file's contents, or an array of such strings for
  repeated `items`. A file or output path must be named in argv; a path
  argument in `--call` is refused before DIRECTORY opens (exit 1). A
  text argument cannot ask for stdin when the call itself used stdin.
- **A call that sends** takes DIRECTORY's lock; a second waits for it
  within the lock's wait, then exits 1 with the busy line. Reads, waits
  and `pending` take no lock.

## Text

- **Plain UTF-8 lines,** no colour, no wrapping. A document prints its
  header line, its fields, its acts and, for a watch's subject, its
  digest. Text follows temper's words and may change with them.
- **Acts as calls,** without the `temper ctl DIRECTORY` prefix; a keyed
  act's call ends with `--key NAME`. A proposable act says to whom; a
  refused one says why, and prints no call. An offered act with no tool
  prints its name and ` (no tool)`, with no call.
- **Spend in one amount, ctl's:** a hundred of the deployment's spend
  units, printed with its two decimals, so `spent 1.20 of 5.00` is 120
  of 500 spend units. An AMOUNT argv reads is the same amount: digits,
  then at most a point and one or two digits. A duration prints in
  whole seconds, `N seconds`, never scaled.
- **An act's outcome** prints what was made or decided and its numbers:
  `done: task 41, chat`; `proposed: p3/17, to maintainers`; `decided
  first: by ada, accepted, 14:02`; `deleted: project 3, fabrig`.
- **What a call sends first** prints on stderr, a line each: `kept: `,
  the request's operation, then its outcome as an act's prints. No name
  and no key. A restored proposal's line prints its identity alone,
  `kept: chat, proposed: t3/17`, with no recipient.
- **What it does not send** prints a line on stderr too: another
  party's kept requests, `kept: N for party P, unsent while it is not
  signed in here`; the records the client dropped at start, `dropped: N
  kept records these tools cannot read`.

## JSON

- **`--json` prints the result record instead:** one JSON object on
  stdout, the result's fields by their names in the table, in snake
  case, numbers as jig's integers, no floats: spend in spend units,
  durations in nanoseconds, a wall time in nanoseconds since the epoch.
  The JSON is the contract for scripts; a record's fields are those its
  reference page names it by, as the code's goldens hold them.
- **The `kept:` lines,** under `--json`, are one JSON object a line on
  stderr: `operation` and `outcome`, as the act's; another party's,
  `party` and `unsent`; the dropped, `dropped`.
- **`help --json`** prints one JSON array: with no group, each group
  and each of the client's tools by its name and line; with GROUP,
  every record of the group; with GROUP VERB, every record of that name.
  Each record is whole: its name, line, every form with every argument,
  result, keyedness and notes. An argument's `kind` distinguishes
  `content` (a file or stdin in argv, inline words in JSON) from `file`
  (a file path or stdin in argv) and `path` (a literal local path).
- **`--call`'s arguments** are named as `help --json` names them. An
  AMOUNT among them is a JSON integer of spend units: `{"budget":
  13000}` is argv's `--budget 130`.

## Exit status

| Status | Meaning | Prints |
|---|---|---|
| 0 | a read answered, an act done or proposed, a wait's condition met | the result |
| 1 | ctl failed: usage, DIRECTORY refused, unreadable or busy, the address not on loopback, nothing listening, the engine unreachable or the link down past its deadline, signed out, a request past the client's limits, a name the client holds already, unknown past the retention, not kept | one line on stderr, `temper ctl: ...` |
| 2 | refused by the engine, a key conflict among them; a wait's subject no longer visible to the party; and the two refusals below | the refusal, typed in JSON, in words in text, with the alternatives it names |
| 3 | a wait's timeout, or its subject's watch ended, its condition not met | the current document, or the last, and its digest |
| 130, 143 | ended by `SIGINT` or `SIGTERM` | nothing more; what it sent stays kept |

- **Two refusals before a call exit 2,** not 1, with nothing sent: a
  retired tool, whose line says what replaced it, and `task stop`
  without its reason.
- **An argument refused before a call** names the tool, the argument
  and what it takes, from the same specification as help: `temper ctl:
  task activity: --limit COUNT takes a count from 1 to 32; temper ctl
  help task activity`. The line is at most 240 bytes, ends with the
  tool's help call, and is the same for argv and `--call`.
- **An act refused for want of a retained answer's place** prints
  `temper ctl: the engine holds its N answers of the last day; room
  again at TIME` and exits 2; nothing was made, and the same key sends
  it again once there is room.
- **Nothing listening says so at once:** `temper ctl: nothing listens
  at ADDRESS; is temper running?`, exit 1, before the engine has
  answered anything in this call. Once the call has heard the engine, a
  refused connection is the link down, and its deadline holds, so that
  a wait outlives the engine's restart.
- **The engine's watches all in use:** `temper ctl: all the engine's
  watches are in use, by open pages and waits; close one, or wait and
  call again`, exit 1.
- **The deadline says what it waited for,** one stderr line, at most
  240 bytes, holding no request's words and no secret. A sign-in's or a
  sign-out's call says `temper ctl: the engine at ADDRESS did not answer
  within 30 s`. Any other says, after `temper ctl: `:

  | Outstanding | The line |
  |---|---|
  | the link | `the link to the engine at ADDRESS did not come up within 30 s` |
  | the stream's first answer | `the engine at ADDRESS took the connection but its stream did not answer within 30 s` |
  | a read's answer | `the engine at ADDRESS did not answer a read within 30 s` |
  | an act's outcome | `the engine at ADDRESS gave no outcome for this act within 30 s` |
  | an act answered busy | `the engine at ADDRESS last answered this act busy; no outcome within 30 s` |
  | an act answered busy, a table full | `the engine at ADDRESS last answered this act busy: PHRASE are full, at most N; no outcome within 30 s` |
  | an act answered not ready | `the engine at ADDRESS last answered this act not ready; no outcome within 30 s` |
  | an act's answer lost | `the last answer to this act from the engine at ADDRESS was lost; no outcome within 30 s` |

  A call that acts adds what is true of its act until it has answered:

  | The act at the deadline | Added |
  |---|---|
  | not sent | `; it was not sent` |
  | kept, under a `--key` the call names | `; it is kept, and the same --key may be tried again` |
  | kept, under a name the table drew | `; it is kept, and the next call that sends tries it again` |
  | sent once and never kept, under a `--key` the call names | `; it is not kept, and the same --key and file may be tried again` |
  | sent once and never kept, under a name the table drew | `; it is not kept, and calling again is a new request` |

- **An exit 1 that says unconfirmed, or a key conflict found by ctl
  itself,** is ctl's bug; the page `ctl` says to report it.

## Keys and kept requests

- **A named key is the engine's key:** the first 16 bytes of the SHA-256
  of `temper-tools`, a zero byte and the name. jig scopes it to the
  party. The same name asked again by the same party, within the
  engine's retention, is the same request and gets the first answer;
  the same name with another ask is refused as a key conflict, exit 2.
  The name, not DIRECTORY, makes a request the same. Past the retention,
  which `me` prints, the name is free again.
- **A named request is built from the call and `me` alone,** never from
  the clock: a deadline a template gives as a span is sent as that span.
  A rerun after `me` changed what the request is built from is another
  ask, refused as a key conflict.
- **A name the client holds already** is that request where the ask is
  the same: the call waits for its answer and prints it. Under that name
  with another ask, or a name another party's kept request holds, it is
  answered `Held`, nothing sent, exit 1.
- **Acts that decide name the revision the agent saw;** a moved one is
  refused, exit 2. A retained decision answers `decided first:`, exit 0,
  and changes nothing. An unknown proposal answers exit 2: "this
  proposal isn't waiting; it may have been decided or replaced."
- **A request carrying a secret** (`account add-key`, `account
  replace-key`, `account import`, `forge connect` with a FILE, `forge
  replace`) is sent once and never kept: an answer lost or unsent exits
  1 with nothing kept, and `pending` lists nothing of it. The same
  `--key` and FILE again gets the first answer; a name the table drew is
  not kept, so only a name the agent gives can be asked again.
  `account export` takes no `--key`: an export asked again is a new
  request.

## Waits

- **A watched read** waits when given `--since` or `--until`; given
  neither, it reads at once and prints its digest. `--timeout` alone,
  and a wait's flag on a read that is no watch's subject, are usage
  errors, exit 1. There is no `wait` tool.
- **A digest** is the first 8 bytes of the SHA-256 of the subject's
  document as `--json` prints it, without its `digest` field, printed as
  16 hex digits. Two calls of the same tools, under the same limits,
  print the same digest for the same document, so a wait `--since` a
  read's digest never answers at once.
- **`--since DIGEST`** is answered at the first delivery whose digest
  differs; **`--until CONDITION`** at the first delivery that meets it,
  the first included; both, at the first that does both. `--until
  changed` is answered at the first change after the watch's first
  delivery. Waits are level-triggered: deliveries between are
  coalesced, and the answer is the document as it is when answered.
- **A watch that ends under a wait** answers it: met where the
  condition is `ended` and the subject ended; refused, exit 2, where the
  party may no longer see it; otherwise not met, exit 3, with the last
  document and its digest. A task wait on `ended` or `replied` counts a
  task ended only when a read of it returns its number and a terminal
  phase. A tree or run whose watch ended prints `tree ended (watch)` and
  its rows as the `last observed snapshot`; with no delivery at all it
  answers `gone`, exit 2. An engine that stops ends no watch: the wait
  goes on while it comes back, within the link's deadline.

## Cut pages

- **Every result has a ceiling,** in rows and bytes. A text cut prints
  how much was left and the call that reads the rest; `me` prints a
  `cut:` line, and JSON a `cut` field. A path is never cut; a program's
  identifier or manage URL is whole or omitted, JSON's then null.
- **Long texts are paged:** `chat show`, `task activity`, `task turn`
  and `task text` take a cursor or an offset. A cut ends with `N bytes
  left; read on with: CALL`; the last page with `no more`. JSON carries
  `from`, `total` and `next` (null at the end).
- **A cut page says so first.** A read whose own call takes `--from`
  (`task text`, and `task turn` with `--part`) prints its position as
  its first line, as well as at its end: `FIELD page N of M holds B
  bytes; L bytes left; read on with: CALL`, or `part P page N of M holds
  B bytes; ...` for a part; on the last page `no more` takes the place
  of the bytes left and the call. An uncut text prints no such line.

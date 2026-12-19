# temper ctl

Kind: concept

temper ctl is the command line through which an agent works in a deployment for a person, each call a read, an act or a wait in a process of its own.

## What it is

- **A call** is `temper ctl DIR GROUP VERB [ARGUMENT...] [--json]`.
  A group (`task`) has tools (`task show`). One-word tools: `me`,
  `inbox`, `sign-in`, `sign-out`, `link`, `pending`.
- **Help:** `temper ctl help` prints this page, then the groups, a
  line each; `temper ctl help GROUP` the group's tools; `temper ctl
  help GROUP VERB` one tool's usage, arguments and result.
- **`DIR`** is private and holds one party's sign-in and unanswered
  requests. Every call names it. A manual directory saves the engine's
  address; a Box-bound one finds its own running Box by deployment and
  data directory, not by saved address.
- **A read** prints a document: a header and its fields, then, where
  something can follow, `acts:`, the calls ready to copy, and, where a
  wait can follow, a `digest:`.
- **An act** asks the engine for a change and prints its outcome.
- **A wait** is a read given `--since` or `--until`: it blocks until
  the subject changes, or meets a condition, or its timeout passes.
- **The party** is who `DIR` is signed in as. `temper ctl DIR me`
  prints it, with its projects, its bounds and how long the engine
  keeps its requests.

## How it changes

**Manual sign-in (unbound DIR).** `temper box` and `temper-box serve` print
a sign-in link. Pass it on stdin; `DIR` then holds the token every
later call uses:

```
temper ctl DIR sign-in -
```

A link signs in once. `sign-out` ends the sign-in and leaves the token
empty; a call then exits 1 until the next sign-in.

**Box-bound DIR.** Use the directory reported by `temper box connect`
(temper help box). It signs in a deployment owner, including authority
for writes. Manual sign-in, asked links and stdio MCP are unbound only.
`sign-out` ends just the bound sign-in. Each call that reaches the Box
keeps it signed in. If it ends, signed out or unused past its lifetime,
stop and ask the person to rerun setup; ctl never signs in again by
itself. In scripts, redirect unused stdin from `/dev/null`.

**A request is kept** in `DIR` from the moment an act sends it until
the engine's answer is durable. A call cut short, by a signal or a
link down past its deadline, leaves its request kept, and the next
call that sends sends it again under its key, printing the answer on
stderr: `kept: message, done: task 41, message`. A request the engine
has not answered yet holds no other act: the line says `unanswered`,
and the call goes on with its own act. `temper ctl DIR pending`
lists what `DIR` keeps, and sends nothing.

## What temper guarantees

- **The exit status says who answered:**
  - 0: a read answered, an act done or proposed, a wait's condition
    met;
  - 1: ctl failed: usage, `DIR` refused or busy, signed out, ctl's
    bounds, nothing listening, engine unreachable or link down past
    its deadline. The engine refused nothing;
  - 2: the engine refused: a key conflict, a revision that moved, a
    subject no longer visible, no room for another answer (below);
    or ctl refused, sending nothing, a retired tool or `task stop`
    without its reason. Its line says what to do instead where there
    is something;
  - 3: a wait's timeout, or its watch ended, its condition not met;
    it prints the last document;
  - 130 or 143: ended by `SIGINT` or `SIGTERM`; what it sent stays
    kept.

  An exit 1 that says unconfirmed, or a key conflict found by ctl
  itself, is a bug of ctl's: report it as a finding.
- **A key makes an act happen once.** The same key for the same
  request, from the same party, within the retention `me` prints,
  answers the first outcome again and changes nothing.
- **A full engine says when it has room.** The engine keeps each
  act's answer for that retention, and a set number of them:
  `temper ctl: the engine holds its N answers of the last day; room
  again at TIME` (exit 2) means it has no room for another, and
  nothing was made. A call that can wait until TIME waits and goes
  on; one that can't stops at once. Send the same act with the same
  key after TIME.
- **An unbound wait reconnects across an engine restart,** within
  the link's deadline. A Box-bound wait ends when its Box restarts:
  start a new call using the same directory.
- **A decision names the revision it saw.** When the revision has
  moved, the engine refuses it (exit 2): read again, then decide.

## Acting on it

**The loop:** read, act from the read's `acts:`, wait, then read
again.

```
temper ctl DIR me
temper ctl DIR me --until waiting
temper ctl DIR inbox
temper ctl DIR task show TASK --tree
temper ctl DIR task message TASK TEXT --key KEY
```

`repository make` and `copy` answer `kept`; `--until adopted` waits.

`project make NAME --key KEY` makes a project; `project show` reads it,
`project fund` sets spend and `project amend` changes visibility.
`project delete PROJECT --key KEY` deletes your own project, a fresh
store's default among them, with no confirmation. End its live tasks first;
a refusal names their roots. PROJECT is a number, sent even after it leaves
`me`, or a name from `me`; an unknown name sends nothing. The same number
and key get the first answer after deletion too. `project show` then says
`project 3 was deleted`, exit 2 (temper help project).

**Waits.** A read of one subject waits when given `--since DIGEST`,
the digest a read of it printed, or `--until CONDITION`, or both:
`--since` returns once the subject differs from that read; `--until`
once the condition holds, at once if it holds already; both, once
both do. `--until changed` returns at the subject's next change.
`--timeout DURATION` bounds it: 300 seconds unless given, at most
3600. The subjects, and their conditions beside `changed`:

- `me`: `waiting`, something waits on your party;
- `inbox`, with no flag: `waiting`; `updates`, an unread update;
- `task show TASK`, with no flag: `ended` (done, failed or
  cancelled); `waiting-on-me`, over the task's tree; `held`;
  `replied`, once a chat waits on someone, holds, closes or ends;
  `phase:PHASE`, a live phase in any case;
- `task tree TASK`, `task run TASK`: `ended`, by delivery or watch end.
  A tree watch end says `tree ended (watch)`; rows are the
  `last observed snapshot`. No live run meets at once.
  No delivery: `gone`, status 2;
- `task list`, without `--after` or `--ended`: none;
- `account list`: `usable`, an account your work may use; `settled`,
  no sign-in or check you asked still in progress;
- `forge list`: `settled`, no set up, connect, install or repository making;
  `connected:FORGE`; `made:FORGE`, its first repository made;
- `change show TASK`: `pull`, `ci:pending`, `ci:passed`, `ci:failed`,
  `held`, `landed`, `cleared`.

- **Keys:** an act takes `--key KEY` where its usage shows one,
  required or optional; reads and waits take none. A key is 1 to 64
  lower-case letters, digits or hyphens. Agents that share a party
  give their keys a prefix of their own, such as
  `review-41-`. A key is never reused for new work.
- **TEXT** is one argument, or `-` to read stdin to its end; a call
  reads stdin once.
- **Secrets** (a model's key, a forge's token or private key, an
  account's record) are read from a file: regular, owned by you, with
  no permission for group or others. Never type one or pass it as an
  argument. ctl sends a secret once and keeps nothing of it: when its
  answer is lost (exit 1), the same call with the same key and file
  gets the first answer.
- **Links:** ctl prints the links a person or a browser must open,
  such as a sign-in to a model's provider or a forge's install page,
  and never opens one. After opening one on the engine's machine,
  wait for what it settles.
- **JSON:** `--json` prints one object, its keys in snake case.
  `--call FILE` reads one call as JSON, `{"tool": "task message",
  "arguments": {...}}`, the arguments named as `temper ctl help GROUP
  VERB --json` names them and `key` among them; `--call -` reads it
  from stdin. A tool that reads a file, such as a secret or
  `sign-in`'s link, takes its arguments on the command line, never in
  `--call`.
- **The forge:** read its diffs, reviews, CI runs, logs and branches
  with tools of your own, at the numbers and links ctl prints. What
  temper owns there, its branches, its pull requests and their
  landing, changes only through temper.

### MCP setup

Use unbound directories only. Sign in a private `DIRECTORY` for each agent as a service with only
the role it needs. Run the line for your program:

```sh
claude mcp add --transport stdio --scope user temper -- temper ctl DIRECTORY mcp
codex mcp add temper -- temper ctl DIRECTORY mcp
```

In Claude Code's `settings.json`, put `mcp__temper__help` and
`mcp__temper__read` in `permissions.allow` and `mcp__temper__act` in
`permissions.ask`.

In Codex's `config.toml`, under `[mcp_servers.temper]`, set
`default_tools_approval_mode = "writes"` and `tool_timeout_sec = 300`.

Append `--wait-most DURATION` to the server command to cap each wait:
1 to 1,500 whole seconds, default 240. Keep Codex's `tool_timeout_sec`
above that cap.

## Limits

`temper help configuration`: what needs a restart.

- ctl receives up to nine project memberships, covering Small and Standard
  deployments. Its document limit remains 1 MiB.
- ctl reaches an engine on loopback alone: `127.0.0.0/8` or `[::1]`.
- The link's deadline is 30 seconds: no engine answer by then fails
  the call (exit 1), and its line says what it waited for: the link,
  the stream, a read or an act's outcome. An act's line says whether
  it is kept, and whether the same key may be tried again. If all the
  engine's watches are in use, by open pages and waits, ctl says so:
  close one, or wait and call again.
- A wrong argument prints one line naming its tool, the argument and
  what it takes, such as `temper ctl: task activity: --limit COUNT takes a count from 1 to 32; temper ctl help task activity`.
  Naming no tool prints usage: `temper ctl: usage: temper ctl DIR GROUP VERB [ARGUMENT...]; temper ctl help GROUP VERB prints one tool`.
  An unknown group or tool says which, and where help lists them.
- A `DIR` holds one party's sign-in; several parties take several
  directories. Give `temper-box open` a directory of its own.
- Calls that send take `DIR` in turns: a second waits up to 60
  seconds, then exits 1. Reads and waits never wait for `DIR`.
- A kept request is answered only within its retention; past it, its
  outcome is unknown, and reading again tells what happened.
- ctl opens no browser, runs no program.

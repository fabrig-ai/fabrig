Contract: running a run on an LLM program the person signs in to, Claude Code first: how the backend is chosen, the program's status check, its sign-in, its configuration directory and environment, the terms smith keeps and what a program weakens; hosts that place runs on program sources, and the people whose logins they hold, depend on it.

# Programs as backends

How smith's agent runs a run on an LLM program
in place of its own loop: the program, Claude Code first, runs as the
agent's child, signed in by the person through the program's own flow,
and the agent adapts it both ways. The agent process is
[agent.md](agent.md)'s, the host's side [host.md](host.md)'s, and how
Claude Code is run [programs-claude-code.md](programs-claude-code.md)'s.

## In one page

- **One agent process, two backends.** A run runs on the *direct
  backend*, smith's own loop over skein's LLM client, or on a *program
  backend*, a program the agent spawns as its child and adapts both ways.
  Nothing above the agent changes: a host sees a smith agent, its turns,
  calls, notices and one answer, whichever backend runs the run.
- **The grant chooses.** A grant is a credential or a program source's
  name (channel.md). A credential runs the direct backend; a
  program source runs the program its endpoint names. The host chooses
  the source, and the agent never changes it.
- **The person signs in through the program's own flow,** into a
  configuration directory of the host's, never the person's own. Nothing
  of smith's holds the login; the only thing smith reads is the
  program's status.
- **Claude Code is started isolated:** settings the agent writes, no
  credential variable, no setting or hook of the workspace, its built-in
  tools limited to the families the charter grants, and every call of
  one asked of smith's policy through its permission prompt, so that
  none runs unseen by the host (programs-claude-code.md).
- **Sub-agents are programs of their own.** smith's `sub_agent` is
  served through the agent's own MCP server, and each child is a
  program session of its own at the model and effort its LLM names,
  inspect only, side by side with the others (programs-claude-code.md).
- **The terms are rules:** the program as its publisher ships it, each
  person's own subscription through the publisher's flow, nobody paying
  for or reselling its use, its name in plain text only.
- **What it weakens is said:** the budget may pass its ordinary pool by
  one completion; compaction and a command's bounds are the program's; a
  command can read the login, so a host that keeps a person's logins
  takes only that person's runs; managed settings are outside the
  agent's reach.

## One agent process, two backends

- **Nothing above the agent changes.** A host's half spawns one agent
  process per run (agent.md; host.md), and the
  channel, the host's domain and the host see the same records whichever
  backend runs the run.
- **The direct backend** is the agent's own loop: its sessions make
  completions over skein's LLM client with the credential the run was
  granted.
- **A program backend** runs main's conversation as one program process,
  the agent's child, started for the run and ended with it. The agent's
  component `smith-protocol-program` adapts it
  both ways: what the charter says becomes the program's
  command line, settings and input (programs-claude-code.md), and what the program
  says becomes smith's turns, calls, notices and answer.
- **The child is inside the run's containment.** The agent's tree is the
  run's (host.md), so a cancel, a drop or the host's stop
  ends the program with the run, and its own children with it. An
  agent that aborts closes nothing, so
  on Linux each program process is started to die with its agent (programs-claude-code.md).
  On macOS the agent starts the program directly, and an abort leaves it
  running until its host ends it.
- **The run is still smith's.** Its charter, budget, result contract,
  host tools, `finish`, `deliver` and `wait`, its messages, parking and
  answer are the run's on either backend ([../domain/README.md](../domain/README.md)). What the program does in
  place of smith's own loop is `programs-claude-code.md`'s, and what that weakens
  is below (What it weakens).
- **The inline agent has no program backend.** `smith-inline-agent` runs
  in its host's process, with no child of its own,
  so it runs the direct backend only. A host runs a run whose grant
  names a program source on a spawned agent.
- **Sub-agents are smith's, each a program of its own.** Main's
  conversation is the program's, and the program's own sub-agents are
  withheld (programs-claude-code.md). smith's `sub_agent` is served through the agent's own
  MCP server when the charter grants the sub-agents family, and the run
  answers each call by starting a child: a program session of its own,
  the agent's child too, at the model and effort of the LLM the call
  names, or main's, on the program source its account is granted.
  Children on a program backend are granted inspect alone and run side
  by side (programs-claude-code.md). A sub-agent's LLM never runs on a program under a
  direct main: a start that grants a program source for a sub-agent's
  LLM's account, and not for main's, is refused at the entrance.
- **Open runs keep the program across their turns** (programs-claude-code.md): a text reply
  ends the program's turn, not the program, and the run listens as on
  the direct backend; a message while it listens is the program's next
  user message.

## Choosing the backend

- **From the run's grant.** The charter's main LLM names the account
  that pays for it (charter.md), and the host grants that
  account (channel.md):
  - **a credential,** a bearer or a key: the direct backend, on its
    endpoint's dialect;
  - **a program source's name:** the program backend, running the
    program its endpoint's configuration names (agent.md) by
    the program's name: `claude_code`, Claude Code, the one program this
    document adapts; its executable is `claude`. A grant of a program
    source for an endpoint that names no program is a credential the
    agent cannot install.
- **The host chooses the source,** since it decides who pays. The agent
  runs the run on the grant it was given until the run ends: it never
  moves a run to another account or another source, at a limit or
  otherwise (programs-claude-code.md).
- **A program source is usable** when the program's status, run in the
  source's environment, says it is signed in the way the source
  needs. For Claude Code: `claude auth status` exits 0, and its answer's
  `authMethod` is `claude.ai`, a person's subscription. A check answers
  one of:
  - **usable;**
  - **not signed in:** the status exited 1, the program's own answer:
    smith's program child, which starts it on Linux, never exits 1 (programs-claude-code.md);
  - **signed in otherwise,** naming the answer's `authMethod`, since
    another method pays with something other than the person's plan;
  - **failed,** with its detail: the program missing or unable to run
    (execute denied, by a confined run's reach among others), naming
    its path, its status not ended within its deadline, or an answer
    that does not read.
- **A usable answer may name an email:** its `email` field, reported beside
  *usable* for the host to pass on. It is words to show, and no check depends on
  it: a field that is missing, not a string, empty, past 255 bytes or holding a
  control byte is no email, and the answer stays usable.
- **The check is smith's,** in two places:
  - **the host's half** checks a program source when its host asks (host.md), so that a host places a run on a program only
    where the login is usable. When to ask is the host's: smith's local
    host checks its program accounts at startup;
  - **the agent** checks again at a program run's start, before the
    program starts, since a login may lapse in between. A check other
    than usable ends the run before its first turn (programs-claude-code.md).

## The person's sign-in

### The program's own flow

- **Once per host and source:** `claude auth login`, run in the source's
  environment, on a terminal the person holds. A host's setup may
  hand that command the terminal, as `smith login` does; over SSH the person pastes the code
  Claude Code shows.
- **Signing out** is `claude auth logout`, run the same way: by the
  person on the terminal, or by the host's half when its host asks (host.md).
- **Nothing of smith's holds the login:** no grant, record, setting,
  transcript, trace, event or environment of smith's holds it, nor a
  token `claude setup-token` makes. The only thing smith reads is the
  status's answer, and of it the fields that section names.
- **Per host.** A login is its host's: one that lapses or is refused
  makes its source unusable on that host alone, and the person is told
  the host and the command to run there. Claude Code warns three days
  before a login expires.
- **A program source has no subject smith can read:** the status names no
  stable identifier of the account, and an email it names is not one. A host
  names it to people by that email where the status names one, and otherwise
  by its holder's display name.

### The configuration directory

- **The host's own, never the person's.** Each program source's login
  lives in a *configuration directory* of the host's, never the person's
  `~/.claude`, at the cost of one more sign-in, so that the person's own
  settings, hooks and plugins never load into a run.
- **One per source, named by the source.** A program source's name is 1
  to 32 characters of `a-z`, `0-9` and `-`, and its configuration
  directory is that name in the *programs directory*, so that a person
  may sign in several subscriptions on one host. The programs directory
  is private; a host's sign-in makes each configuration directory,
  private, and only the program writes a login in it.
- **The source's environment.** Every command of a program source, its
  status, sign-in, sign-out and runs, runs with:
  - `CLAUDE_CONFIG_DIR` set to the source's configuration directory;
  - `ANTHROPIC_CONFIG_DIR` set to `anthropic` in the source's
    configuration directory, `<programs directory>/<source>/anthropic`,
    so that the Anthropic profiles Claude Code reads, an active
    `oidc_federation` profile among them, are the source's own and never
    the host's `~/.config/anthropic`. Nothing of
    smith's makes, reads or removes that directory: a missing one holds
    no profile. `HOME` and `XDG_CONFIG_HOME` stay the caller's, since a
    run's commands read them;
  - no other variable whose name begins `ANTHROPIC_`, the caller's
    `ANTHROPIC_CONFIG_DIR` among them, nor
    `CLAUDE_CODE_OAUTH_TOKEN`, nor a cloud provider's variables
    (`CLAUDE_CODE_USE_` and a name after it, `AWS_BEARER_TOKEN_BEDROCK`).
    Claude Code takes each of these before a subscription's login (in
    `-p`, `ANTHROPIC_API_KEY` whenever it is present), so that a credential in the host's own environment never
    stands in for the subscription. Among them:
    - a key or a token: `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
      `CLAUDE_CODE_OAUTH_TOKEN`;
    - a named Anthropic profile: `ANTHROPIC_PROFILE`;
    - the federation variables: `ANTHROPIC_FEDERATION_RULE_ID` with
      `ANTHROPIC_ORGANIZATION_ID`;
    - an endpoint or a provider's settings: `ANTHROPIC_BASE_URL`,
      `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX`,
      `CLAUDE_CODE_USE_FOUNDRY` and the rest of the two families.
- **What no variable clears, the status refuses.** Claude Code can also
  find a credential outside the environment and the source's two
  directories: a Claude apps gateway session, which it ranks above every
  other, and a profile in the host's `~/.config/anthropic`, should a
  release not honour `ANTHROPIC_CONFIG_DIR`. Whatever stands in for the subscription, the status run in the
  source's environment names its `authMethod`, which is then not
  `claude.ai`: the source is *signed in otherwise*, its runs
  end before their first turn (programs-claude-code.md), and the person is told the method.
- **The settings file** in the directory is the agent's (programs-claude-code.md): written
  whole, by durable replace, with the same content
  for every run, so that runs on one source never race over it.

## The terms it keeps

Anthropic allows a person's own Claude Code to run in a product under
conditions. smith keeps each as a rule of its own:

- **The program runs as its publisher ships it:** an unmodified binary,
  found by its path (agent.md), never patched or replaced,
  and no way of signing in to it removed or hidden.
- **Each person's own subscription, through the publisher's flow:** each
  person signs in with their own account through the program's own
  sign-in. smith never collects, stores, lends or forwards
  the login, nor a token made from it.
- **Nobody pays for or resells its use** on the person's behalf, and
  nothing of smith's stands between the subscription and Anthropic: the
  program makes its own requests.
- **Named in plain text only:** a host may say that a run runs on Claude
  Code, and names no product, feature or company after it, nor shows
  its logo. smith's own words say "through Claude Code".
- **A host's slots bound its runs at once,** a program run's as any
  other's: a run on a program counts as one run.

## What it weakens

- **The budget:** the program makes its completions without smith
  reserving each one's most first, so a run may pass its ordinary pool
  by one completion of each of its programs then running, main's and
  its children's (programs-claude-code.md), which the reserve takes, and stops at its next
  turn (programs-claude-code.md).
- **The program's, not smith's:** the bounds on a tool's output, a
  command's timeout, read before write and match before edit. The
  transcript tells what the program did; it does not make it smith's.
- **Two compactions:** the program compacts within its session as it
  judges, and smith still compacts at its own line. The program's own compactions cost what they cost, uncounted:
  a completion's usage is what its assistant message reports (programs-claude-code.md).
- **A retried first call:** when a window's first call fails after the
  program took its user message, the retry resumes the session (programs-claude-code.md)
  and sends the message again, so the program's session holds it twice.
- **Symbolic links:** the prompt judges a built-in call's paths by
  their names, reading nothing (programs-claude-code.md), and the program follows a link
  that a workspace tool's write would not,
  so `Write` and `Edit` may change a file outside the start's
  directories through a link inside them. Containment, where the host
  has it, bounds them.
- **A command can read the login.** `Bash` runs what the model writes,
  and a command, like any the run starts, reads what the run's tree can,
  the configuration directory's login among it. A program's login on a
  host is so readable by the runs on that host, and a subscription
  serves one person: a host that keeps a person's program logins takes
  only runs that person's accounts pay for. A host's reach (agent.md) that
  grants the run its own source's directory alone keeps every other
  login out of its commands' reach, but not its own source's, which its
  program must read. A
  host that serves one person is unaffected.
- **Managed settings,** which a machine's administrator sets for Claude
  Code, still apply above the settings the agent writes, and are outside
  its reach. A host runs program runs only on a machine whose managed
  settings it accepts.
- **The prompt tool's shape** is not documented by the program; the live
  suite checks it.
- **A scripted run on a subscription** rests on `-p` without `--bare`,
  which Claude Code says will stop being the default. The agent never
  passes `--bare`, and the live suite finds the release in which `-p`
  stops reading the login.
- **Children read only:** a child on a program backend is granted
  inspect alone (programs-claude-code.md), where a direct backend's may write.

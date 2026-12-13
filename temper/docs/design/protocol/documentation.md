# Documentation in the binary

Provisional, 2026-10-26, revised 2026-11-11. temper's documentation,
for agents: pages in the repository, compiled into the binary, read at
the command line by the agents that run and drive temper and by
temper's own runs through a host tool. It builds `../draft/archive/agent-docs.md`
(the readers, the map, the kinds and the voice); this document is its
contract for the pages and their machinery, and `../client/ctl/README.md` for ctl's
help. People read the site, which is outside temper's design.

## 1. In one page

- **For agents.** The operator's agent runs the binary, the driver
  works through `temper ctl`, and temper's runs read with `read_docs`,
  except Ask temper, which reads with `see help`
  (`../domain/agent/agents.md`, 1). Every page is written for an agent
  about to act.
- **Pages in `temper-docs`' `help/`, one table.** The crate holds the
  pages' files in its own directory, `temper/crates/temper-docs/help/`,
  and a row per page: its name, kind, title, summary and text. The table
  is the map (2.4), and the directory equals it.
- **Six kinds, each with its template and bound:** `index`, `concept`,
  `walk`, `recipe`, `way` and `reference`, the last generated from the
  code's tables (2.2).
- **Compiled in, as data.** `temper-docs` holds every page as static
  text, and the functions that find, page and search them. It decides
  nothing and has no state: the same binary always says the same thing.
- **An agent reads a page as it reads a file:** a page of it from an
  offset, or the sections matching some words. A run's read is answered
  where the call is decoded, deciding nothing and recorded nowhere
  (section 5).
- **Checked against the code it describes.** Step tests hold the table
  to the directory, each page to its kind's template and bound, every
  command line in a page to its parser, every address to a page, every
  named setting field to its table, the placeholders to their set, and
  the generated pages to what their tables render (section 6).

| Reader | Who | Reaches the text by | Needs first |
|---|---|---|---|
| The operator's agent | sets up and keeps a deployment for a person: `init`, `box` or `serve`, a forge, accounts, an upgrade (`binaries.md`) | a shell, often before anything is configured: help works before `init` (section 4) | the index, a walk, the binary's reference |
| The driver | works through a deployment for a person: adopts, asks, follows, answers, decides, configures | `temper ctl`, a process per call; a coding agent the person runs outside temper, through the skill that carries the page `ctl` (4.1) | the page `ctl`, then each result's acts; a group's reference; a concept when the model surprises it |
| temper's own runs, except Ask temper | a chat, a coder | its charter's instructions, its host tools' descriptions, and `read_docs`; no shell into temper | the settings' concepts and reference, the recipes, the limits |
| Ask temper | configures how work runs for a person | its charter's instructions, its host tools' descriptions, and `see help`; no shell into temper | the settings inventory, then each setting the change touches, whole, by the addresses the inventory names; it explains from what it reads and from temper's pages (`../domain/agent/agents.md`, 1), its instructions naming no list of pages |

- **The moments:** first contact (the index, then a walk); every call
  (its result and acts); a failure (the error, its remedy, an address);
  a surprise in the model (the concept); configuring (the settings'
  concepts, their reference and the recipes).
- **QA reads what a user reads.** A pass is given a walk and its rung
  (`../../development/qa.md`, section 3), never a list of commands, so
  a rename reaches it through the walk. A step it finds only in the
  design or the source is a finding (`../../development/qa.md`,
  section 6).
- **People read the site,** the user's: it may render any page of
  `temper-docs`' `help/` as it is; nothing here is written for it.
  `temper open`, a person's terminal, keeps its usage line alone.

## 2. The source

### 2.1 A page

- **One file** of `temper-docs`' `help/`, the generated ones under
  `help/reference/`, named by its stem in lower case, letters,
  digits and `-`, at most 32 bytes, unique across both: `landing-rule`.
- **Its head:** its first line is its title, `# ` and at most 80 bytes;
  then a line `Kind: K`; then its summary, one paragraph of one
  sentence of at most 200 bytes. Its sections are its `## ` headings,
  each at most 80 bytes.
- **UTF-8 with no control character but the line end,** so that its
  rendered size is known (section 3) and a walk's `Expect:` quotes
  ctl's output as it prints, its ` · ` among it. Its examples are
  fenced blocks, as an agent types them.
- **Links** between pages are `temper help NAME` in the text, NAME in
  lower case, which the step test resolves; a word of capitals after
  `temper help` is a placeholder, never a link.
- **Placeholders:** one set, defined once in the index, and no other in
  a written page: `DIR` (ctl's directory), `CONFIG`, `DATA` and `CACHE`
  (the three directories), `FILE`, `TEXT`, `KEY`, `TASK`, `PROJECT`,
  `FORGE`, `INSTALLATION`, `ACCOUNT`, `REVISION`, `PROPOSAL`, `PROVIDER`.
  A walk that needs another value names it in `Before you start`. In a
  fenced line that starts `temper `, a word of capitals is one of them,
  or one that a walk's `Before you start` declares, in a bullet that
  starts with it in a code span. Reference pages print the tables'
  argument names (`../client/ctl/tools.md`, 1).
- **Where it lives** is the repository: a change of behaviour and the
  page that tells it land in one change.

### 2.2 The kinds

| Kind | Bound | Headings, in order | Names |
|---|---|---|---|
| `index` | 6,144 bytes | free; it names every other page but the reference pages once, by `temper help NAME` | `index` alone |
| `concept` | 12,288 bytes | `What it is`; `How it changes` (optional); `What temper guarantees`; `Acting on it`; `Limits` | the map's nouns |
| `walk` | 12,288 bytes | `Before you start`; numbered steps, `## 1. …`; `Clean up`; `Next` | the map's walks |
| `recipe` | 3,072 bytes | `Goal`; `Settings`; `Enforced and followed`; `Checking it took` | the map's recipes |
| `way` | 8,192 bytes | numbered sections, `## 1. …`, from 1; free otherwise | a way of working temper ships: `how-temper-builds-temper` |
| `reference` | 32,768 bytes | a heading per row, its usage's words | generated (8.1 of the draft) |

- **A way** is read by a person as well as an agent: a person reads
  `how-temper-builds-temper` with `temper help`, and Ask temper with `see
  help` (`../domain/agent/agents.md`, 1); the client draws it nowhere
  (`../client/pages/README.md`, *temper's own way*). Its summary is the
  line under its title, of up to two sentences.
- **A walk's step** holds its commands, then a paragraph that starts
  `Expect:` with the output's first line verbatim, then one that starts
  `If not:` with each other outcome a sound temper gives and its act.
- **A concept** gives no verb's arguments or flags (`Acting on it` names
  its ctl tools and host tools), and its `Limits` link the page
  `configuration` for what needs a restart.
- **At most 96 pages,** `MAX_PAGES`.

### 2.3 The voice, checked

- **For an agent about to act:** the present of `main`; steps in the
  imperative; one fact a sentence.
- **temper's words,** each defined once, in its concept; never a word of
  the design's: no crate, no section number, no kit's name.
- **Exact:** commands as typed, values with their units and bounds,
  outputs verbatim, a limit as a fact.
- **Nothing twice:** a fact lives on one page and others give its
  address. The exit classes and the wait conditions are `ctl`'s; what
  needs a restart is `configuration`'s; a verb's syntax is its row's.
- **True of `main`:** no page describes what `main` does not do. A
  behaviour and the text that tells it land in one change.

Outside code spans and fenced blocks, a written page holds none of these
words of the design's: `jig`, `smith`, `skein`, `.md`, `temper-` (a
crate's prefix). The rest of the voice is the writer's and the review's.

### 2.4 The map

The map's single copy is `temper-docs`' table, a row per page; this
section is its design. It lists the end state: a page joins the table
with the part that makes it true of `main`.

| Noun | Concept | ctl groups | Covers |
|---|---|---|---|
| ctl | `ctl` | the client's: `sign-in`, `sign-out`, `pending`, `help` | a call's loop (read, act, wait), the wait conditions, keys and kept requests, acts and the revisions they name, the exit classes, JSON; the forge read with tools of the agent's choosing, and what temper owns there changed only through temper |
| deployment | `deployment` | `deployment`, `worker` | the engine, the workers as settings, a box, a server, the three directories, the configuration document |
| party | `party` | `me`, `party` | people and services, roles, pools, signing in to temper, credentials as files |
| project | `project` | `project` | projects, their home, their members |
| forge | `forge` | `forge` | kinds, modes (connected, managed, owned), GitHub's App and installations, the repositories a forge reaches |
| repository | `repository` | `repository` | adoption, its role, the home, the landing branch, CI and checks |
| account | `account` | `account`, `model` | LLM providers, accounts, sources, keys, a provider's sign-in, a program's login, a move between deployments, models |
| task | `task` | `task` | tasks and their parts (tree, activity, turns, run), delegates, phases, a task's own holds and their release, stop and cancel, amendments, a task's settings revision |
| hold | `hold` | `hold` | a placed hold: its owner, its mode (stop or drain), its scope (a task's subtree or a project), what lifts it; placed by `task hold` and `project hold` |
| chat | `chat` | `chat` | a conversation, its template, following it as a task, closing it |
| goal | `goal` | `goal` | tracked work, priority, plans, advisors |
| change | `change` | `change` | a change's way to landing: its pull request, CI, gates, queue, repairs, holds, merge; what the forge shows and temper does not |
| landing | `landing` | `landing` | a landing task: its members, each candidate with its base, its gates' receipts and runs, its proof, the turn; a repository's receipts (`repository receipts`) |
| finding | `finding` | `finding` | something found that is not its finder's to fix now: a labelled issue in the project's home, its kind, severity, area and state; triage (route, backlog, drop) |
| qa | `qa` | `qa` | QA after landing: the marks of what a user can now do, the chooser, the passes on the newest cleared `main` |
| inbox | `inbox` | `inbox` | what waits on the party: questions, proposals, escalations; updates |
| proposal | `proposal` | `proposal` | proposals of every kind, deciding, withdrawing |
| settings | `settings` | `settings` | the settings and their kinds, applying, proposing, running work; `run-confinement` as the deployment owner's list of projects requiring a fence on new assignments, empty by default |
| revision | `revision` | `revision` | revisions, the history, restoring, moving running work to the newest |
| charter | `charter` | (settings) | a charter's fields and defaults; the forge's charter |
| template | `template` | (settings) | a template's fields and defaults |
| policy | `policy` | (settings) | a policy's fields and defaults; the rules |
| landing rule | `landing-rule` | (settings) | a landing rule, the deployment's and a project's |
| budget | `budget` | (none) | what work spends, budgets, deadlines |
| playground | `playground` | `playground` | the demo, its fakes, starting it |

- **Walks:** `box` (a local box from nothing to a landed change, and
  back), `server` (a long-lived deployment), `forgejo` and `github`
  (connecting each, GitHub's shared App read-only among them),
  `configure` (changing how work runs), `upgrade`.
- **Recipes:** "review before landing", "a tester that cannot land", "a
  weekly budget". Each comes with the part that makes it true.
  - `review-before-landing`: a person's review on the forge added to a
    project's landing rule, as one approval of a project role, beside
    whatever gates the rule asks and the reviews its ways name (the
    stock's rule 1 asks none: `configuration/stock-settings.md`, 1).
    The forge merges nothing the rule covers until the approval is met.
  - `tester-that-cannot-land`: a charter whose tools lack the delegate
    family and a template of that charter with a report contract and no
    goal branch: its runs are offered no `change`, `goal`, `delegate`
    or `deliver`, and what they find reaches the repository through
    another task's change. Removing delivery tools does not restrict host
    access. Only a confined assignment fences the tester's shell; an
    unconfined one has the worker account's access. An edit does not
    contain a tester already assigned (`../domain/worker/reach.md`, section 1).
  - `weekly-budget`: a project's period spend, renewed each week.
- **Reference pages:** `ctl-GROUP` for each group, `commands` for the
  binary's, `host-tools`, `settings-fields`, `configuration` (its
  members, and which need a restart), `limits` (the bounds),
  `way-file` (every part of a way's file, of `ways.toml` and of a role's
  grant) and `way-gallery` (the ways temper ships).
- **The rules:** every group names its concept; a concept may cover
  several groups, or none; a row's name, kind and noun are the table's,
  and the gate holds the directory to the table. A noun, walk or recipe
  the design does not name is no row.

## 3. `temper-docs`

A crate of no side (`../README.md`, section 9), `#![no_std]` with `alloc`,
that depends on nothing of temper's and that `temper-box-shell`,
`temper-client-tools`, `temper-client-shell-cli`, `temper-engine-smith` and
`temper-client-view` depend on.

- **The table:** `PAGES: [Page; N]`, each `Page { name, kind, title,
  summary, text }` as `&'static str` (kind an enum of section 2.2's six),
  its text the file's whole bytes by `include_str!`, in this order:
  `index`, then the concepts, walks, recipes, ways and reference pages,
  each by name. The table is written by hand; the step test (section 6)
  keeps it equal to the directory.
- **`HOW_TEMPER_BUILDS_TEMPER`:** that page's row as a `const Page`, the
  table's entry its copy, so that the client's view takes this page alone
  and its bundle none of the others.
- **`find(name) -> Option<&Page>`**, by the exact name.
- **`page(page, from, bytes) -> Cut`:** the page's text from byte
  `from`, cut at the last line end whose rendered size is within
  `bytes`, or, for a line longer than that, inside it at a character's
  boundary; with `next`, the
  exact offset where the cut stopped, or none at the end. Sizes are
  rendered sizes, as the text renders in a JSON string: 2 bytes for
  `"`, `\` and a line end, 1 for every other byte, a character beyond
  ASCII its bytes. A `from` past the
  end answers an empty cut with no `next`.
- **`search(words, limit) -> Hits`:** the sections in which every word
  appears, a page's head (its title, kind line and summary) being a
  section of its own, headed by its title, at offset 0, case folded on
  ASCII, in the table's order, then the section's: each hit the page's
  name, the section's heading, the section's offset, and the section's
  first line holding the first word, cut to 120 bytes at a character's
  boundary; at most `limit`
  hits, with whether more matched. Words are split on whitespace, at
  most 8 of at most 32 bytes each; more, or longer, is refused naming
  the bound.
- **`skill::text(version, commit)`:** the skill's whole file (4.1) for
  the release given, its front matter, its head and the page `ctl`,
  generated here beside the pages it reads, so that it is never written
  apart from them. Where the skill's file goes is ctl's
  (`../client/ctl/command-line.md`, 1.1), and not this crate's.
- **The reference example** (`configuration/reference.md`, 1), in the
  crate's `reference/`: `temper_docs::reference` holds each of its files,
  its four documents and its README, as a `pub const` of its text by
  `include_str!`, for the tests and tools that read them. No product
  code names them, and a const is linked only where it is used, so the
  example stays out of every binary, as its README says.
- **What it holds is its own:** its tests read only its directory, and
  another package reads a page or the example through this API, never by
  path (`../draft/archive/own-files.md`, 2).

## 4. `temper help`

Every binary's `help`, `BINARY` its name (`../cli/README.md`, 5):

- `BINARY help pages` prints the page `index` whole.
- `BINARY help NAME` prints the page whole, as its file holds it, and
  exits 0; a name that is no page exits 1, printing `BINARY: no page
  NAME; BINARY help lists them`.
- `BINARY help --search WORDS...` prints at most 20 hits, a line each:
  `NAME: HEADING: LINE`, then `and more; narrow the words` when more
  matched; none exits 1, printing `BINARY: nothing matches`.
- `BINARY help commands` prints the page `commands` for the binary's own
  table (8).
- It reads no directory and no configuration: it works before
  `temper-box init`. `BINARY -h`, `--help` and `help` alone print the
  binary's page from its table, its public commands, flags and
  variables (`skein/docs/design/runtime/shell-table.md`, 1.2); `temper ctl
  help` prints the page `ctl`, then the tools
  (`../client/ctl/testing.md`, 5).

### 4.1 The skill

`temper ctl skill` (`../client/ctl/command-line.md`, 1.1) writes the
page `ctl` as a skill, the one file of a skill directory named
`temper`: a coding agent the person runs outside temper, Claude Code
or Codex, reads it when its work is temper's, then drives `temper
ctl` from a shell as the driver does (1). It is a reader of the pages,
generated from them, never written apart.

- **Its form is Agent Skills'**
  (https://agentskills.io/specification), which both programs read:
  the skill's file, YAML front matter between two `---` lines, then
  Markdown. Read on 2026-12-07, as the draft's sources gave it
  (`../draft/external-agents.md`, section 10).
- **Its front matter** holds `name` and `description` alone, the two
  fields every reader takes. No field grants a tool or an approval,
  which stay the person's.
  - `name: temper`: the skill directory's name, as the format requires
    (1 to 64 lower-case letters, digits and single hyphens).
  - `description`: what the skill is for and when it applies, the words
    a program matches a task against: working in a temper deployment for
    the person through `temper ctl`, reading what it holds, asking,
    answering, deciding and waiting there. One line of at most 512
    bytes of printable ASCII, written as a plain YAML scalar, with no
    `: `, no ` #`, and no indicator or quote first, so that every reader
    takes it as written. That is within the format's 1,024 characters and
    the cut both programs make when they list every skill's description
    in each session: Claude Code's at 1,536 characters, Codex's whole
    list within 2% of the context window.
- **Its body** is a head ctl generates, then the page `ctl` whole, as
  `temper-docs` holds it (3), byte for byte. The head is short, in the
  pages' voice and placeholders (2.1, 2.3), and says:
  - which release wrote it, `VERSION (COMMIT)` as `temper --version`
    prints them, and that the same command writes it again after an
    upgrade;
  - that `DIR` is the person's: they name it and sign it in, and the
    agent never chooses, makes or signs in one;
  - that credentials are files the agent never prints, copies or gives
    as an argument: `DIR`'s `token`, a sign-in link, a service's
    credential file;
  - that the engine's address must be on loopback where ctl runs
    (`../client/ctl/command-line.md`, 1.1);
  - where the rest is: `temper ctl help`, `temper ctl help GROUP
    [VERB]`, `temper help NAME` and `temper help --search WORDS`.

  Its `temper ctl` examples are fenced lines, as a page's are, so that
  the pages' parse test reaches them (6).
- **Bounded:** a program reads the whole file into its context when the
  skill applies, so the file, front matter and head included, is at
  most 12,288 bytes of UTF-8 and under 500 lines, within the format's
  advice of 500 lines and 5,000 tokens. The page `ctl` grows within
  what that leaves; the skill never cuts it.
- **A Box-bound head** names its literal ctl directory and binds the generated
  bytes as `setup/box-connect.md`, section 4 specifies. The page and size bound stand.
- **The same release writes the same standalone skill:** it reads only the
  compiled page and the release, no directory, configuration or
  deployment.

## 5. `read_docs`, for agents

- **Declared in every charter but an asking charter (asking, with settings
  at most; `../domain/agent/tools.md`),** whose
  runs read the same pages through `see help` (`../domain/agent/tools.md` and `../domain/agent/ask-temper.md`
  ), by `temper-engine-smith`, beside the
  forge's reads (`../domain/agent/tools.md`): `read_docs` with either
  `{"topic": NAME, "from": OFFSET}`, `from` 0 when absent, or
  `{"search": "WORDS"}`, never both. A topic is a page.
- **Answered at decode.** The engine's protocol layer decodes every
  admitted call (`../domain/routing.md`, 2); a `read_docs` call it
  decodes is answered there, from `temper-docs`, as an undecodable call
  is answered, but as a success: the root relays the answer with no
  commit, no record and no check of authority. Documentation is the
  same for every run, so no authority covers or refuses it, and a call
  asked again is answered the same.
- **Its answer,** rendered by `temper-engine-smith` as every answer
  is, never past `DOC_ANSWER`, 2,048 bytes whole: for a page, its name
  and title, a cut of at most 1,536 rendered bytes, and either `next:
  OFFSET` or `end`; for a search, at most 8 hits, each its page's name,
  heading, offset and line, with whether more matched; for a name that
  is no page, `no topic NAME` and the hits of a search for NAME's
  words. Each part's bounds (a name's 32 bytes, a heading's 80, a
  line's 120, a title's 80) make the whole fit `DOC_ANSWER`, which a
  step test proves at the bounds. The start refuses a configuration
  whose `core.call_answer_bytes` or local agent's `tool_payload` is
  below `DOC_ANSWER`, naming it, as it refuses other answers that
  cannot fit (`configuration/limits.md`); every shipped profile's
  are above it.
- **A read,** which smith may run beside others (smith's
  `domain/run.md`, 5.2).

## 6. Testing

| Where | What |
|---|---|
| `temper-docs`' step tests | the table equals its `help/`'s files, in name, kind and bytes; each page's head within 2.1's bounds; each page within its kind's bound, its headings its kind's (2.2), a walk's steps each with `Expect:`; `index` names every concept, walk and recipe once; every `temper help NAME` in a page names a page; placeholders (2.1) and the voice's words (2.3) in written pages; `page` over a page's lines (a cut at a line end, a long line cut at a character, `from` past the end, `next`); `search` over a small fixture table (all words, case, order, the limit and more) |
| `temper-box-shell`'s step tests | every fenced line of every page that starts `temper ctl ` parses with ctl's argument parser to a tool, cut at its first shell operator (`|`, `>`, `<`, `;`, `&&`) and each placeholder replaced by a value of its kind (`PROPOSAL` by `t1/1`, a number's by `1`), and every one that starts `temper-box ` and names another command parses with the binary's; each reference page equals what its table renders (`settings-fields` first, from ctl's `FIELDS`, `../client/ctl/tools-acts.md` 1), printing the page as it should be; every setting field a written page names in a code span as a path from its kind (`charter.model.name`) resolves to a row of `FIELDS`; a page that says a ctl group or tool does not exist (`no ctl group `NAME``, `NAME (no tool)`) fails when the table has it, so a tool's landing finds the pages that deny it; `temper help`, `help NAME`, an unknown name and `--search` print and exit as `documentation.md`, section 4 says; the skill's whole text (4.1) goes through the same check of fenced lines, its head's `temper ctl` lines among those checked |
| `temper-docs`' step tests of the skill | the skill (4.1): its front matter is `name: temper` and a `description` of one plain line within 512 bytes, and nothing else; the whole file within 12,288 bytes and under 500 lines; its body the head, naming the release it is given, then the page `ctl` byte for byte |
| `temper-client-shell-cli`'s step tests | `--for`'s folders as `../client/ctl/command-line.md`, 1.1's table gives them, for each program and each way its variables are set, unset or empty, and its refusals; `temper ctl skill` on the host's fake disk, its environment's `HOME` a scratch folder: the skill's file's bytes on stdout with neither flag; `--out DIR` and `--for` each program making the missing folders, writing the skill's file and printing its path; a second write replacing the first by a rename; each refusal of `../client/ctl/command-line.md`, 1.1 with nothing written; no DIRECTORY opened and nothing sent |
| `temper-engine-smith`'s step tests | `read_docs`' schema; a page's first and next cut; a search; an unknown page; both members, or neither, answered as an error naming what is wrong |
| the engine's domain world | a run's `read_docs` call answered with no commit, no record, and the run going on (one story) |

None is a story of the real loop or of the process tier, and none adds
to a suite's time beyond milliseconds.

## 7. Open questions

- **Translations.** Default: English only.
- **The site.** None renders the help pages: `temper help`,
  `read_docs` and the skill (4.1) are their only readers, through
  `temper-docs` (the user, 2026-11-30).
- **A page of a release's changes,** read by Ask temper when
  a release's revision changed a default (`../draft/configuring.md`,
  3.2). Default: a page `releases`, newest first, joining the map with
  the first release.

## 8. The reference pages

Each reference page is rendered from one table by the crate that holds
the table, checked in under `temper-docs`' `help/reference/`, and held
equal to its rendering by its crate's step test (section 6), which
compares the rendering with the page `temper_docs::find` gives, prints
the page as it should be, and, asked to write
(`SKEIN_CODEGEN_WRITE=1`), writes the file in `temper-docs`. The test
reads the page through `temper-docs`' API, and `temper-docs`' own test
holds the table to its files, so a page's change runs both. A table's text (its lines and notes) is documentation,
in section 2.3's voice.

| Page | Its table | A row |
|---|---|---|
| `commands` | the binaries' tables, as the page is compiled (8.1; `temper_shell::table::commands_reference`), and each binary's own, as its `help commands` prints it (`temper_shell::table::commands_page`; `../cli/README.md`, 5) | a command, under each binary that runs it, its public ones first, then its internal ones: its words, forms, line, arguments and notes |
| `ctl-GROUP`, a page per group | ctl's tools (`temper-client-tools`; `../client/ctl/tools.md`, 1) | a tool: its usage, line, arguments, result line, keyedness and notes |
| `settings-fields` | `FIELDS`, beside the settings form's decoder (`temper-settings-form`; `../client/ctl/tools-acts.md`, 1) | a member of a shape |
| `host-tools` | the host tools' declarations (`temper-engine-smith`; `../domain/agent/tools.md`; `../domain/agent/declarations.md`) | a host tool: its name, its description, whether it reads or writes, when a run is offered it, then each member of its input's whole form at every depth, a nested member indented under its parent, with its type, bound, whether it is required and its description, and, for a tool taking a `what`, each `what` with the members it requires and takes; in the one order the run's tool list has |
| `see` | `see`'s addresses (`temper-engine-smith`; `../domain/agent/ask-temper.md`, 1) | an address: its form, each form the instructions' line brackets a row of its own (`settings charter N`, `task N tree`), a line on what it answers, and the addresses one level down, its `see:` line |
| `limits` and `limits-engine` | the limits' names: `limits` temper's, those `application.limits.overrides` takes (`temper-service`'s, the setup's `setup.*` and the box's `box.*`), and `limits-engine` jig's, those `engine.limits.overrides` and a worker's `limits.overrides` take (`jig-protocol-config`) | a named limit: its dotted name, its unit (a count, bytes, milliseconds), the stock's value (`configuration/limits.md`, one stock), a line |
| `configuration` | the file's table, `temper.toml`'s keys (`temper-config-shell`; `configuration/file.md`, 5 and 7), and each binary's own, as its `help config` prints it | a key: its shapes and set, its form and bound, its default, a line; then each member of `temper.json` and where it went, a key or `configuration/moved.md`, section 3's words |
| `way-file` | the way reader's names (`temper-protocol-ways`; `way-reader.md`, 1.3) | a name, under its place: the executors it is for, its values and bound, what leaving it out means, its line, and who else sets its value |
| `way-gallery` | the gallery's entries (`temper-protocol-ways`; `way-gallery.md`, 2 and 3) | an entry: its kind and what it shows; what a held one needs; a built one's files whole, and how it is taken |

- **`host-tools`' text is the run's:** the page renders the same
  description a run reads beside each tool, at most 160 bytes, and each
  member's, at most 120, a top-level member's present, never empty, a
  nested one's where the whole form gives one: bounds and presence that
  `temper-engine-smith`'s step tests hold; so a run's tool and its page
  never differ, and a tool added without its words fails the gate. The
  page gives the whole form, where the run's list carries the declared one
  (`../domain/agent/declarations.md`, 2): a run that needs a member its
  list leaves out reads it here.
- **`host-tools` keeps within its page bound by shared forms:** a
  subtree that two or more members anywhere on the page carry the same
  (an object's members, or an enum's set of values) is rendered once, in a
  `## Shared forms` section at the page's end, under the name of a member
  that carries it (`wake`, `authority`); each member carrying it reads its
  type, requiredness and description as any member's, then `the \`wake\`
  form, under Shared forms.` in place of its members or values. The
  renderer finds the repeats in the whole forms themselves, never from a
  list written beside them, so every member, type, requiredness, value
  and description is on the page once at least, and the page and the
  decoders never differ.
- **`host-tools` says who holds each tool,** since a run reads one page
  for every run: its lead says `A run calls only the tools in its own
  list: a tool here that your list lacks is not yours.`, and each tool's
  line after `A read.` or `A write.` says when a run is offered it, read
  from the one rule that offers it (`../domain/agent/declarations.md`, 1),
  never written beside it: `Offered to every run but an asking one.`;
  `Offered where the run's charter names the F family and its authority
  holds it.`, F the tool's family; `Offered to an asking run, where its
  authority holds the asking family.`
- **`limits` and `limits-engine`:** each parser of overrides looks a
  name up in its names table before anything else, refusing a name the
  table lacks as unknown, so that a name the parser takes is a row; a
  step test applies every row's name at the stock's value, so
  that a row is a name the parser takes. A row reads its value from the
  stock, never a copy of it. jig gives its own names as a list beside
  its parser (`jig-protocol-config`'s `names` module), each with its
  unit, its line and its value's reader, generic to jig's applications,
  which temper renders as `limits-engine`; temper's table, in
  `temper-service`'s `limits` module beside its parser, holds its own
  and the setup's and the box's, which their crates give as lists
  beside their parsers. A line is at most 120 bytes, so that each page
  stays within 32,768.
- **`configuration`:** every key is read at a start, so a change to any
  of them needs a restart; the page says so once, and the concepts'
  `Limits` link `configuration`. The reader reads every key through its
  row, so a key the reader takes is a row, and `temper-config-shell`'s
  test holds the page equal to the table's rendering
  (`configuration/file.md`, section 8). The page `configuration-engine`
  is gone: the file has no jig part.
- **`configuration`'s last section, `The merge command`,** gives the
  contract a repository's `.temper/hooks/merge` is written to
  (`tooling.md`, 4.1; `hooks.md`, section 5) to whoever writes one, a
  repository's own file that no member names. Its words sit beside the page's renderer,
  which reads the bounds and the `PATH` it names from the limits that hold
  them, so the section cannot drift from them.

### 8.1 The page `commands`

The compiled page names each command's binary
(`../draft/deployment-binaries.md`, section 9, item 6): it is rendered
from the deployment's tables and the box's, in this order, the
client's, `temper-engine`'s, `temper-worker`'s, `temper-agent`'s and
`temper-box`'s (`../cli/README.md`, 6 and 7).
`temper-box-shell`'s step test holds the checked-in page equal to that
rendering, since the box's crate links every table.

- **Its head:** the title `temper's commands`, `Kind: reference`, and
  one line: `Every command of temper's binaries, a section each: its
  usage, what it does, its arguments and its notes. A command two
  binaries share is written under the first and named under the
  others.`
- **A section per binary,** `## BINARY`, then the table's line, then
  each of its commands as a section of its own, `### BINARY WORDS` (`###
  BINARY` for the bare form, `### run as PROGRAM` for one run as
  another name), its public commands first, then its internal ones, in
  the table's order, as `commands_page` renders one.
- **A command an earlier table holds,** the same `skein_shell::Command`
  value, is named, not written again: its heading and its usage lines
  under this binary's name, then `As BINARY WORDS, above.`, naming the
  first binary's section. So `temper-box forge fetch` points to
  `temper-engine forge fetch`, and `temper-box program-login` to
  `temper-worker program-login`.
- **Bounded as every reference page** (32,768 bytes); each binary's
  `help commands` still prints its own table alone, by `commands_page`.

## 9. Errors

What an agent meets when something goes wrong is documentation at the
point of use (`../draft/archive/agent-docs.md`, section 3), and the most read.

- **An error is one line, at most 240 bytes:** what is wrong, in the
  concept's words; the value or bound that made it so; and the act that
  mends it, as a call to copy, or the page that explains, as `temper
  help NAME`. `temper ctl: settings file item 2: charter.alternatives:
  at most 63; remove one` is one; `invalid form` is none.
- **Its areas,** each with its own renderer: ctl's own failures (exit
  1, `temper-client-tools` and `temper-client-shell-cli`); the
  engine's refusals as ctl renders them (exit 2, jig's and the forge's
  words, `temper-client-domain` and `temper-client-tools`); the
  binary's refusals at a command's start (`temper-box-shell`, `temper-service`'s
  startup, the box's and setup's); a run's host tools' error answers
  (`temper-engine-smith`).
- **Typed refusals are rendered from one table** per area, a row per
  refusal with its words: the engine's refusals are enums, so a step
  test holds that every variant has a row. A free-form error (a start's
  check of the document) keeps its words where it is made, under the
  same rule, and the area's golden tests hold its lines.
- **The words are documentation:** written in the pages' voice, never
  quoting a design's section; a remedy names the tool by its words
  (`settings show`), as `help` prints it.
- **An area is brought to the rule** by an inventory of its lines
  (each line, where it is made, what makes it fire), its words
  rewritten, and its golden tests updated, in one landing per area; a
  page that quotes a changed line changes with it.

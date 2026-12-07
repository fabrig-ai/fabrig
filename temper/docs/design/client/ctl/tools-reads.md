# The tools' reads

This document holds the tools' reads, split from [`tools.md`](tools.md).

## 1. Reads

A read answers with a document, or a page and its cursor, and, for a
watch's subject, its digest (4). It needs no key.

| Tool | What it answers | jig's |
|---|---|---|
| `me` | the party, when its sign-in expires, its projects with their roles and pools, what waits for it counted, the bounds of what it may create, configured provider offers and key-byte ceilings, the retention, whether the deployment's budgets are on (`budgets: on` or `off`) | `me` |
| `deployment budgets` | whether the deployment's budgets are on, `budgets on` or `budgets off`, for any party; pools, spend and budgets print in every other read either way, ctl being the internal surface (`tools-acts.md`, 1, `deployment budgets on\|off`) | `me` |
| `inbox [--project PROJECT] [--kind questions\|proposals\|escalations\|person-tasks\|results\|replies\|offers] [--root TASK] [--after CURSOR]` | what needs the party, oldest first, each need with its *since*, its bound and whether it is overdue (`results.md`, 1, *`inbox`'s needs*), a chat's card with the question it asks about under it, `asks about task T's question Q`; then, on the first page, where `--kind` is none or `offers`, the standing offers of the party's chats it isn't attending, each with the `task accept` line that takes it, `--root` keeping a chat's alone; then updates, each with its acts (`../../domain/copies/following.md`, 7, *Needs you through `temper ctl inbox`*) | `inbox`; the forge's `offers`, and its `decided` of each project a chat's question is in |
| `waits --project PROJECT [--kind party\|question\|dependency\|resource\|account\|host\|delegate\|news\|step\|room\|turn\|sign-off] [--party PARTY] [--due DURATION] [--after CURSOR]` | every live wait in the project, a line each: its task, its kind and object, *since*, bound and what happens at it, and who hears; overdue first, then by bound, then by task, a page and its cursor (`results.md`, 1, *`waits`*); `--kind` takes a kind as `task show` prints it, PARTY a party's number, DURATION a duration as `--timeout` takes one, at most 30 days | `waits{project, kind, party, due}` (jig's `client/domain/contract/reads.md`, 1.2) |
| `project show PROJECT` | the project: its name, whether it is public and, if so, its public page's path, and its homes, its roles, each with its parties and its spend per period, and its policy's spend per period; its open period, its number, start and next start (`../../domain/routing.md`, 7), its budget and what is reserved, spent and left of it; and each party's pool in it, with the same numbers. A deleted project, its read answered gone (jig's `client/domain/contract/reads.md`, section 1), prints `project 3 was deleted` on stderr, exit 2, where one unknown prints `unknown` | a project, and its spend's first page |
| `task list --project PROJECT [--parent TASK] [--label chat\|goal] [--tracked] [--mine] [--ended] [--order activity\|priority] [--after CURSOR]` | task lines of one group: the live tasks, or with `--ended` the ended; with `--parent`, that task's delegates alone | `tasks{query}` (jig's `client/domain/contract/reads.md`, 1.1, its parent key) |
| `task show TASK [--tree] [--activity COUNT] [--run] [--output]` | a task's document, with its acts, its text saying under `next run:` why a run that can't start waits and what to run; with its live tree, its COUNT latest activity lines, its live run, in one answer; for a copy's holder, then its copy, its offer, its change and its asks, and its state (`../../domain/copies/README.md`, 6; `../../domain/copies/offers.md`, 2 and 7); with `--output`, last, its processes and their kept output as `task output TASK` prints its first page, within what the result's text leaves, a cut ending with `task output`'s read-on line | `task{n}`, `tree{root}`, `activity{n}`, `run{n}`, `processes{n, after}`, `output{n, attempt, process, from}`; the forge family's copy read |
| `role list --project PROJECT [--after CURSOR]` | the project's live standing roles, label 3 (`../../domain/agent/standing.md`, section 6), a line each: its number, its charter, its state, what its period's budget has left, and its Now's first line, its status, or `no status yet` | `tasks{query}` by label, and the notes read of each role's scope by the description `now` (jig's `client/domain/contract/reads.md`, section 1) |
| `role show TASK [--report]` | a standing role: its task's document, as `task show` prints it, then, while a talk is open, `talking with PARTY since TIME` (jig's `domain/tasks/standing.md`, 5.6), then its Now whole, as `Status: note N revision R updated TIME`, its note's name, revision and when it was written, then its body, or `no status yet`; with `--report`, its weekly report whole in the Now's place, the note described `report` read and printed as the Now is, or `no report yet` (`../../domain/agent/standing.md`, section 8) | `task{n}`, and the notes read of its scope by the description `now`, or `report` |
| `landing show LANDING` | a landing: its members, each candidate with its base, each gate's key with its receipt or run, the proof's state, the turn, its stale proofs and faults (`../../domain/landing.md`, section 14) | the forge's family |
| `landing list --project PROJECT [--ended] [--newer-than TIME] [--after CURSOR]` | the project's landings, newest first, with their phases, the turn's holder first, then each train refused a landing with what refused it, since when and its next try (`../../domain/landing-forming.md`, 3), a page and its cursor; with `--newer-than`, every landing on its repositories' landing branches the engine saw after TIME (as `task amend --deadline` takes it, UTC to the minute), with its verdicts and its trailers, from the landing log (`../../domain/after-landing.md`, section 8, and `../../domain/after-landing-storage.md`, section 1) | the forge's family |
| `landing history --project PROJECT [--change TASK \| --landing TASK] [--since TIME] [--until TIME] [--after CURSOR]` | the project's landing history, a page of at most 32 events in its order, or a change's or a landing's, each event a line: its number, time, kind, change, landing, round and unit, head and base, and its kind's fields; the upper bound the first page fixed, and from when the project's changes are whole; a cursor whose event has gone refused, naming the first that remains (`../../domain/landing-history.md`, 5.1) | the forge's read `History` |
| `landing times --project PROJECT [--since TIME] [--until TIME] [--after CURSOR]` | each change's span split into states, 32 a page, then their landings; running totals (`../../domain/landing-times.md`, section 5) | the forge's read `Times` |
| `repository receipts REPOSITORY [--gate GATE]` | a repository's receipts, newest first: gate, key, verdict, run, candidate, time (`../../domain/landing-proof.md`, 1.2) | the forge's family |
| `qa marks --project PROJECT` | the project's marks: landing, words, chosen, waiting or tested (`../../domain/findings.md`, section 8) | the forge's family |
| `follow list --project PROJECT` | the project's follows, one line each: source and target with their branches, the lag and the parity, in `../../domain/forge/follows.md`, section 7's words; then its dependencies, one line each, "dependency 1: fabrig depends on vsr-rs" (`../../domain/forge/dependencies.md`, section 4) | the forge's family |
| `follow show --project PROJECT FOLLOW` | one follow whole: its setting, its task, its lag's entries oldest first, each with its change and state, its skips with their reasons and its parity (`../../domain/forge/follows.md`, section 7) | the forge's family |
| `qa passes --project PROJECT` | the project's QA passes: the cleared main, the marks covered, the tester, its outcome and findings | the forge's family |
| `hold list --project PROJECT` | the project's placed holds: owner, mode, scope, reason, what lifts it, the tasks it holds and exempts, and whether the party may lift it | `holds{project}` |
| `chat show TASK [--before CURSOR]` | a conversation: its asked words where the page holds its start, then turns, words and, where the run's host gives it, provisional text, in order, a page from its end | `activity{n}`, `run{n}`, through `thread`; `task{n}` and its specification's text for the asked words |
| `task activity TASK [--before CURSOR] [--limit COUNT]` | a task's activity, a page from its end | `activity{n}` |
| `task turn TASK TURN [--part PART] [--from OFFSET]` | one turn of the task, TURN as `A.T`, attempt A, turn T, whole: its text, each call and its result | `turn{n, attempt, turn}` (jig's `client/domain/contract/reads.md`, section 1) |
| `task output TASK [--process A.P] [--after CURSOR] [--from OFFSET]` | the processes a task's jobs ran, each with its label (a hook's names the hook), how it ended and how long it took, then their kept stdout and stderr in stream order, a page, from the first process's start or from PROCESS, CURSOR and OFFSET as a page's read-on line gives them (*`task output`* below) | `task{n}`, `processes{n, after}`, `output{n, attempt, process, from}` (jig's `client/domain/contract/output.md`, 3 and 4) |
| `task notes TASK --project PROJECT [--after CURSOR]` | a page of the notes of the task's own scope, each whole, as a chat's document pane reads them: number, revision, description, body | `notes{project, task}` (jig's `client/domain/contract/reads.md`, section 1) |
| `task text TASK [--field specification\|instructions\|result] [--from OFFSET]` | one bounded UTF-8 chunk from the stored specification words (default), effective instructions or kept report, joining sequential backend pages within the tools’ window, with total bytes and continuation | `task_text{n, field, from}` |
| `task tree TASK` | a task's live tree: its root and each row its window holds, a chip a line, and what it folds (`results.md`, 1) | `tree{root}` |
| `task run TASK` | a task's live run: its attempt, its provisional text where its host gives it, its current call | `run{n}` |
| `task runs TASK [--after CURSOR]` | a task's attempts, oldest first, a page and its cursor: each its number, when it was claimed, started and ended and how, then its sources (`../../domain/agent/project-charters.md`, 6): the build, the settings revision, the project's set, its revision and source, or none, and each guide its agent read, its repository, commit, path, bytes, whether whole and its SHA-256, or `guides: unreported` | a task's history, its attempt rows (jig's `jig/docs/design/client/domain/contract/reads.md`, 1) |
| `settings upgrade FILE` | FILE, or stdin for `-`, read as `settings apply` reads a file, at the newest settings file format: its notices on stderr and the file on stdout, rendered from its items in `FIELDS`' order, each set's value as `settings show … --json` prints it, an edit as written, an overlay with the members it replaces and its `charters`, `instructions` and `parts` as written, `format` only above 1 (`../../protocol/configuration/file-formats.md`, 6); reads no directory its overlays name, sends nothing and needs no sign-in; a file refused prints the decoder's refusal, exit 1. Writes no file | none: the client alone |
| `settings show` | the settings: the newest revision's number; each setting, by kind and number with its name, following its default or a change and the revision that last changed it; each revision held, with who decided it, when, the proposal it came from and how many live tasks hold it; the pending proposals of settings | `settings` |
| `settings show charter NUMBER [--revision REVISION]`, `settings show template\|policy NUMBER`, `settings show rules` | one setting's value whole, as the newest reads it, or a charter as held REVISION reads it; with `--json`, the value in the form `settings apply` takes. A REVISION no longer held exits 2, `temper ctl: revision R is no longer held; its record is in temper ctl revision show R, and the held ones in temper ctl settings show` | `setting{kind, number, revision}` |
| `settings show charter NUMBER --project PROJECT [--reason REASON]` | the charter a new task of PROJECT naming charter NUMBER, a number or a name, would run by, its instructions assembled as its runs read them, each source headed by a line naming where it came from and its size in bytes: the project's charter, its file `.temper/charters/NAME.md`, its set's revision and source, and the charter whose settings it runs by, or the charter's own text, the stock's or set whole; then the deployment's lines, the overlay over that charter, where it has one (`../../domain/agent/project-charters.md`, 2). With `--reason`, a reason as jig names it, only the parts a run woken for it reads, after the instructions; without it, every part, each headed by its reasons. With `--json`, the read's document whole. `--revision` beside `--project` is refused, exit 2 | `setting{kind, number, project}` (jig's `jig/docs/design/domain/engine/project-charters.md`, 7) |
| `charter copy NUMBER [--into DIR]` | writes charter NUMBER's words, a number or a name, without its overlay's, the stock's text or the charter set whole, into `.temper/charters/NAME.md` under DIR, the working directory where it names none, making the directories it lacks, as a project's charter file in the form `../../protocol/temper-dir.md`, 3.3 writes, with no front matter; prints the path and its bytes. A file already there is never written: exit 1, `temper ctl: .temper/charters/NAME.md exists; charter copy never writes over a charter's file`; so is a charter with no name, and words the form can't write, naming the part and the line. Sends nothing but the read | `setting{kind, number}` |
| `settings show project-questions PROJECT [--revision REVISION]` | a project's questions (`../../protocol/configuration/settings-kinds.md`, 1): the value stored, or the stock's, marked so, with none | `forge`, kind 6 |
| `settings show charter-words NUMBER [--revision REVISION]` | a charter's words: the value stored, or the stock's, marked so, or that it has none | `forge`, kind 9 |
| `settings show landing-rule NUMBER [--project PROJECT] [--revision REVISION]`, `settings show forge-charter NUMBER [--revision REVISION]` | one of temper's settings (`../../protocol/configuration/settings-kinds.md`, 1): a landing rule of the deployment's, or of PROJECT's, or one of the forge's charters, 1 the change's and 2 its reviews'; its state from jig's `settings`, its value from the forge's read; with `--revision`, the value that revision set, while it remains in the history; with `--json`, the value in the form `settings apply` takes | the forge's `Setting { kind, scope, number }` (`../forge/served.md`) |
| `settings show template-goal NUMBER [--revision REVISION]` | template NUMBER's work (`../../protocol/configuration/settings-kinds.md`, 1, kind 11): `design` and `close_out`, the value stored, or, with none, neither, marked so; with `--revision`, the value that revision set, while it remains in the history; with `--json`, the value in the form `settings apply` takes | the forge's `Setting { kind: 11, scope: 0, number }` (`../forge/served.md`) |
| `settings show project-landing PROJECT [--revision REVISION]`, `settings show project-gates PROJECT [--revision REVISION]` | a project's landing and its gates (`../../domain/landing-settings.md`, 1.1, kinds 4 and 5): the value stored, in the names and forms `settings apply` takes for them, or that it has none; with `--revision`, the value that revision set, while it remains in the history; with `--json`, the value in the form `settings apply` takes; the line a too-large revision item prints names this call. Without `--revision`, where the answer has `stock`, first, before the value, the line `NAME's .temper/ at COMMIT12 isn't read: WORDS; NAME runs by temper's stock until a landing fixes it.` (`../../domain/forge/temper-dir-stock.md`, 4). Without `--revision`, after the value, a line for each of the answer's `files` (`../../domain/landing-settings.md`, 1.4; `../forge/records.md`, *A project's ways*): `repository OWNER/NAME: gates and tiers from .temper/ci.toml at COMMIT12, revision N; its entry here is ignored`, or `repository OWNER/NAME: gates and tiers from its settings`, then, indented two spaces, `.temper/ci.toml at COMMIT12, revision N, waits for the next start`, or `its file was removed at COMMIT12, revision N; its settings take over at the next start`, and `a read at COMMIT12 was refused: WORDS`, and `.temper/ci.toml at COMMIT12 isn't taken at this start: WORDS` where the row has `not_taken`, in place of its waiting line; for kind 4, where a row's `taken` names a file, `gate_retries, gate_timeout_ms and tier_retries: OWNER/NAME's .temper/ci.toml sets them for its own gates and tiers where it names them`; for kind 4, where the answer has `combine_from`, `combine: HOME's .temper/ways.toml at COMMIT12, revision N, sets it, main MAIN and other OTHER; its value here is ignored` (`../../domain/landing-share.md`, 4). With `--json`, the rows as `files` beside `value`, which keeps `settings apply`'s form, each with its `not_taken` where it has one, and `combine_from` and `stock` beside them where the answer has them | the forge's `Setting { kind: 4 or 5, scope: PROJECT, number: 1 }` (`../forge/served.md`) |
| `settings show project-areas PROJECT [--revision REVISION]` | a project's areas, kind 14 (`../../domain/areas.md`, section 2): the value stored, in the names and forms `settings apply` takes, or that it has none; with `--revision`, the value that revision set. Without `--revision`, where the answer has `stock`, first its line, as `project-landing` prints it; where it has `areas_from` (`../forge/records.md`, *A project's ways*), after the value, `areas from HOME's .temper/areas.toml at COMMIT12, revision N: NAME, NAME; names and words here are ignored, and each entry sets the owner of the file's area of its name`, then, for each stored entry whose name the file lacks, `area NAME is not in .temper/areas.toml: its owner owns nothing`, in the value's order. With `--json`, `areas_from` and `stock` beside `value` where the answer has them, `value` keeping `settings apply`'s form | the forge's `Setting { kind: 14, scope: PROJECT, number: 1 }` (`../forge/served.md`) |
| `revision show REVISION` | a revision: the revision it was made against, when, who decided it (a party, the release or the first start), the proposal it came from, whether it moved running work, and its items, each set with its value whole (or its size, too large, to read with `settings show`), removed or reset, and what it replaced (`was:` its value whole or its size, its default, removed, or not offered), a project's policy item with the policy it set and the one it replaced, temper's kinds' set items read at that revision from the forge and printed whole in text and JSON, their replaced explicit values read at the preceding set found in retained history, with size metadata when unavailable or too large, the forge keeping those values for a restore (jig's `domain/engine/settings.md`, 10); a revision forgotten past the history names the oldest kept | `revision{n}`, the forge’s `RevisionSetting { kind, scope, number, revision }` |
| `proposal show PROPOSAL` | a proposal of any kind, including its settings review: current values, origins, proposed values and the newest revision, each value whole: one past the review document's bound is read whole with `setting{…, proposal}` (jig's `domain/engine/settings.md`, 10) and the current one with `setting{…}`, so a review never shows a value as too large; a retained decided or withdrawn proposal keeps its state; an automatically replaced task proposal is unknown (7) | `proposal{proposer, number}`, `settings`, `setting{…}` |
| `revision list [--before REVISION]` | the history a page, newest first: each revision's record and its items without values, cut at the page's bound with how many more; the last page says whether older ones were forgotten | `revisions` |
| `push list` | the party's devices that pushes go to: each its number, label, when it was added and its push service's origin, never its endpoint whole or its keys (`../../domain/forge/being-told.md`, 1) | the forge's `devices` |
| `dial show [--project PROJECT]` | the party's dial (`../../domain/forge/attention.md`, 4): a line a project `me` lists, in its order, or PROJECT's alone, `PROJECT POSITION`, POSITION `hands-on`, `as-set` or `hands-off`, `as-set` where the document holds no row; with `--json`, `{"dials":[{"project":NAME,"number":N,"position":"hands-off"}]}`; a PROJECT `me` doesn't list refused, exit 2, as `decided list` refuses one | the forge's `dial`, `me` |
| `decided list --project PROJECT` | the party's Decided for you in PROJECT (`../../domain/forge/attention.md`, 5): each decided row as the document holds it, its number, task, time, question, what it took, `overturned` where it is, and `from your chat: task T's question Q` where its `answered` names one, with the head where it has one; then each asked row, its number, task, time and reach; `cut` where the document left rows out (`../../domain/copies/following.md`, 7, *Decided for you through `temper ctl decided`*) | the forge's `decided` |
| `offer list [--project PROJECT]` | every standing offer of the party's chats holding a copy, newest last: each its chat, number, way, title, prompt and whether the chat is attended (`../../domain/copies/following.md`, 7) | the forge's `offers` |
| `deployment census` | deployment document's store census (jig's `client/domain/contract/documents.md`, 1), printed by `results.md`, 1 and 2 | `deployment` |
| `status` | what the deployment's owner must act on: today, each repository whose `.temper/` waits for a restart (`../../domain/landing-settings.md`, 1.4, *A restart said where it's needed*), a line each in the read's order, `restart temper to take NAME's .temper/ at C12: its landing and gates wait for the next start`, then `and N more wait for the next start` where `more` is above 0; with no row, `no restart needed`. With `--json`, `{"restart":[{"repository":NAME,"revision":N,"commit":HEX}],"more":N}`. A party who isn't the deployment's owner is refused by the engine, exit 2 (`results.md`, 3) | the forge's `restart` (`../forge/records-deployment.md`, 1) |

- **The findings' reads,** `finding list` and `finding show`, and a
  goal's reds after landing, `goal show`, are `findings.md`'s, section 1,
  as the milestones' are `milestones.md`'s.
- **A settings proposal's review** derives its groups from the delivered
  settings values, independently of the proposer's reason: *temper
  enforces* for the settings other than a charter's instructions and
  documents, *your agents follow* for those instructions and documents.
  A charter changing both appears in both groups; each group's entries
  name their fields and refer to the whole before and after values.
  Its *Effect* reads `settings` for live-task counts by held revision,
  explains new work on acceptance, no restarts, stays or moves, conversations
  at their next run and incompatible tasks retaining their revision.
  Authority remains current even on a retained charter revision (jig's
  `domain/engine/settings.md`, 4). Counts of tasks eligible to move are not
  available (`../README.md`, section 5). JSON retains the whole values and
  adds `review.groups` with setting and field references and `review.effect`
  with held revisions and their live-task counts, the running choices and
  their default, compatibility conditions and the same explanation. A
  failed inventory read reports unavailable counts, never a count of zero.

- **Temper's revision values** come from a revision-qualified forge read,
  never from the current setting. A value past its share of the output
  bound prints its size and `settings show landing-rule NUMBER
  [--project PROJECT] --revision REVISION` or `settings show forge-charter
  NUMBER --revision REVISION`; JSON includes the same call as `read`.
  That read returns the value set by this revision, even after later
  accepted changes overwrite it. Removed and reset edits retain their
  words, and `was:` retains the replaced-state metadata.
- **A revision's value too large to print** says `too large, N bytes;
  read with settings show charter NUMBER --revision REVISION` for a
  charter, and `too large, N bytes; read current value with settings
  show KIND [NUMBER]` for a template, policy or rules. Among these jig kinds, only a charter
  takes `--revision`; the other reads serve the current value, including
  when the hint appears in a historical revision.
- **`task list` reads one group a call.** jig answers task queries in
  two groups, live then ended, each with its own cursor (jig's
  `client/domain/contract/reads.md`, 1.1). Without `--ended`, the call
  reads live tasks; with it, ended tasks alone, as jig's view does.
  `--after CURSOR` takes that group's cursor, printed unchanged from jig.
  Reading on keeps `--ended`, whose help reads "Only ended tasks".
  To read both groups, an agent makes two calls.
- **A page with no rows that goes on says so:** jig may answer a page
  that walked to its bound and kept none, empty with a cursor (jig's
  `client/domain/contract/reads.md`, 1.1). `task list` prints it `none on
  this page; read on with: task list ... --after CURSOR`, never a bare
  `read on with:` that reads as the end of what it found; a page with no
  rows and no cursor prints `no more`. The inbox's pages, `task tree`'s
  and every other paged read print the same. The Goals page reads such a
  page of ended goals as more to read, never as no ended goals.
- **`task list`'s order:** by number, ascending, without `--order`, with
  `--ended` or without; by activity or priority with it. The tools never
  send jig's other orders, `Changed` and `Ended`: no command line makes
  a call with either, and such a call is refused a command line, never
  given a guessed one, so that a call's command line parses back to
  that call (`results.md`, 1).
- **`inbox` reads needs, then updates,** in the one call. jig reads the
  inbox a group a call, needs or updates, each with its own cursor, and
  each kind in one group. A call reads needs first; while needs has
  more, its page is needs alone. Once needs ends on a page, updates'
  first page follows it when both fit in a page's rows (`bounds.md`, section 1);
  when they do not, the call that reads on starts updates. No page
  passes the rows, and no update is read twice.
- **The inbox's printed cursor** is one group byte, 0 for needs and 1
  for updates, then jig's cursor, whole, or none when the call that
  reads on starts updates; to the agent it stays opaque. The call that
  reads on stays in needs while needs has more, then moves to updates.
  `--after CURSOR` reads CURSOR's group; with `--kind`, a CURSOR of the
  other group is a usage error, exit 1.
- **A page cut by `--limit COUNT`** reads on with the same read without
  `--limit`, `task activity TASK`, or `task activity TASK --before
  CURSOR` with the CURSOR it was given, which prints the page whole, its
  COUNT rows again, then reads on at jig's `before`. `task show TASK
  --activity COUNT` that cuts a page prints `read with: task activity
  TASK`. The printed cursor stays jig's: at most a page's rows repeat,
  and no row is skipped.
- **Provisional text is the run's host's.** An agent process gives none
  (`../../protocol/llm.md`, section 7), and `chat show` and `task run` then
  print none: a run shows by its activity, and its words as each turn
  commits.
- **A conversation keeps its words readable.** `chat show` retains tool
  identities and failures, but leaves call inputs, outcomes and result
  summaries to `task turn TASK TURN`. Those payloads consume no conversation
  text budget. Conversational text shares the bounded window in order;
  an oversized reply keeps its archived part number and continuation.
- **A conversation opens with its request.** Where `chat show`'s page
  holds the conversation's start, its first line with no older page,
  it prints first the task's asked words, its specification's words,
  as a chat's page draws its request (`../pages/chat/conversation.md`,
  1): a run's brief may sit in its system text, which a conversation
  leaves to `task turn`, and its first turn's words be the run's cue,
  so the turns alone never say what was asked. Text prints them as
  `task show` does, `asked: WORDS`, filled by the same specification
  reads when the overview is cut and ending a rest with its `task text
  TASK --field specification --from OFFSET` call (`results.md`, 4),
  ahead of the first line. JSON's `asked` is `{"words": TEXT,
  "read_on": CALL}`, `read_on` null when the words are whole. A page
  with an older one, or a task whose specification's words are empty,
  prints no such line, and JSON's `asked` is null. The words are the
  specification's as it stands, an amendment's once amended. The turns
  print as they did, a run's cue and a brief in its first message
  among them: the asked words are what the task was asked, the turns
  what each run was given.
- **A turn too large for a page** comes in a page by its size in place
  of its bytes (jig's `client/domain/contract/documents.md`, 1). `task
  activity`, `chat show` and `task show --activity` print it as one
  line, its number, its size and the call that reads it: `turn 3.7 ·
  412 KB · read with: task turn 41 3.7`.
- **`task turn`** prints each part of the turn cut to the tools' window,
  each cut with the call that reads on (`--part PART --from OFFSET`). A
  turn past the engine's bound on one read, or the client's limit for
  one document, is answered with its size and that it is past the limit,
  exit 0; the agent reports it as a finding (`bounds.md`, section 1).
- **`task output`** prints what a job's page shows of its processes
  (`../pages/task-output.md`) by the same reads, so with their access
  and retention: a party with a role in the task's project, live or
  ended, its output until its turns' horizon (jig's
  `client/domain/contract/output.md`, 4). It reads the task's document
  too, to know whether it lives.
  - *Its processes,* on a call without `--process`, first: each that
    `processes{n}` lists, from its first page on until a page gives no
    `after`, at most 256, a line each, `process A.P: LABEL · ENDING ·
    DURATION`, the ending and duration in `../pages/task-output.md`,
    2's words (`exit 0`, `signal 9`, `running since TIME` with TIME as
    the tools print one, `no end kept`), no duration where no end is
    kept; past 256, `more processes are not shown`.
  - *Their output,* each process in that order, under `process A.P
    output:`, or `process A.P output from byte OFFSET:` where the page
    starts inside it, read forwards, from `Start` and on from each
    page's `after`, until a page holds its end or answers empty, the
    records it reads decoded as one stream by jig's `output` helper
    (jig's `client/domain/client/helpers.md`, 7). A line prints `out|
    TEXT` or `err| TEXT` by its first run's pipe, and each later run on
    the other pipe on a line of its own, `out+ TEXT` or `err+ TEXT`,
    continuing the line above; a gap prints `N bytes not kept here.`
    and the end `Ended: ENDING after DURATION.`
    (`../pages/task-output.md`, 5).
  - *A page* holds whole lines within the result's text less 512 bytes
    (`bounds.md`, section 1; `task show --output` within what its other
    parts leave). The first line that doesn't fit ends it with `read on
    with: task output TASK --process A.P [--after CURSOR] --from
    OFFSET`: the line's process, the cursor the page holding its start
    was read from, its start being the first byte its first character
    needs, which a pipe's character cut across pages can put on an
    earlier page than its offset, none for a process's first page, and
    the line's offset, so the call that reads on decodes from that
    page and prints from that line, its
    process's later lines and the processes after it. A line longer
    than a page's whole room prints cut at a character, then `rest of
    the line not shown`, and its page reads on from the next line.
    While the task lives, a process with no end kept holds back its
    last line where no line feed ends it, which the read-on line names;
    otherwise the last page ends with `no more`.
  - *Its refusals:* a task the party may not see, a PROCESS the task has
    not, or a CURSOR not that process's, as jig answers them, unknown or
    malformed (`results.md`, 3); a page saying gone, the processes
    listed, then `its output was dropped with its turns` and `no more`;
    no process, `no output yet` while the task lives and `no output was
    kept` once it has ended.
  - *Its JSON* (`results.md`, 2): `task`; `processes`, each as jig's
    `OutputProcess`; `output`, a process each, its `attempt`, `process`,
    `from` and `lines`, a line `{"at", "runs": [{"pipe", "text"}]}`,
    `{"at", "gap": BYTES}` or `{"at", "end": ENDING}`; `dropped`; and
    `read_on`, the call, null on the last page. `task show --output`
    holds the same object as `output`.
- **The forge's changes are read on the forge,** with whatever the agent
  chooses, its API, `git` or a command line of the forge's, as a person
  reads them there: temper is agnostic about how (the user, 10-26). The
  tools give what temper is doing, why, and where it is on the forge:
  each part that has a place there names it by its ids and its address.
  A part of the forge's that the engine does not serve prints "Shown on
  the forge.", with the resource in the forge's words (`../forge/family.md`, 1
  and 2). What temper owns there, its branches, pull requests and
  landings, changes only through temper; what a person does there, a
  review or an approval at a head, they do on the forge as themselves,
  and temper reads it (`../forge/README.md`, sections 4 and 5). Of the forge's
  read family (`../forge/served.md`), the deployment's part is a tool,
  `forge list`, and a change's panel another, `change show` (`areas.md`, area
  6); the others join the table as tools of their own (`README.md`, section 11).
- **A work's documents are temper's own,** though their ref is on the
  forge: `documents show`, `documents versions` and `documents change`
  read them, and `task show` says them on a goal or a chat
  (`../../domain/documents/README.md`, 8).

## 2. Open questions

- **Whole reads saying a cut first** (`results.md`, 4): `task turn` without
  `--part`, `task activity` and `chat show` could print a cut part's
  position before its text, and `task show` its asked words'. Default:
  their end line alone; the paged read each names says so first.

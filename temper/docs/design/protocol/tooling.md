# The project's tooling

Provisional, 2026-11-10. The contract between temper
and a project's own tooling: the `prepare` and `key` commands a project
that lands by turn may name (`../domain/landing-prepare.md`, 1.3, and `../domain/landing-proof.md`, 1.1),
the `merge` command any repository may keep for the merge job
(`../domain/forge/change/repairs.md`), with the `pre-merge` command run before its merge,
and the `close` command any repository may keep
for a goal's closer (`../domain/forge/branches-closer.md`, 1), each its hook
(`hooks.md`); what temper gives them,
what they write, and how they end. temper runs them as jobs on a worker
(`../domain/worker/jobs.md`). What is open is `tooling.md`, section 7.

## 1. In one page

- **Four commands, each optional.** `prepare` makes one repository's
  stack of prefixes and `key` says what one gate's result depends on, both
  paths in the project's home, run at the home's pinned revision;
  `merge` settles the conflicts it knows in a merge in progress, a path
  in the repository it merges, run from that merge (4.1); `close`
  settles what a goal leaves once its changes have ended, a path in the
  goal's branch's repository, run at the branch's tip (4.2). Each of
  these two is the repository's hook, `.temper/hooks/merge` or
  `.temper/hooks/close`, found in the job's checkout, and a repository
  without it has none (`hooks.md`, 4.2, 4.3 and 5).
- **Before a merge job's merge,** the repository's `pre-merge` hook,
  `.temper/hooks/pre-merge`, may give the trees the merge is made from:
  the head's, the commit merged in's and their merge base's. temper
  merges those trees, keeping the merge's real parents, and goes on as
  4.1 says; a hook that is absent, fails or runs out of time gives
  nothing, and the merge is made as before it (4.3).
- **In the stack too:** temper's own prepare runs `pre-merge` and
  `merge` on a member whose merge conflicts, as that change's merge
  job would, and commits what they settle as the member's prefix (4;
  `../domain/landing-prepare.md`, 1.4).
- **A directory, not a forge.** temper fetches every repository the
  command needs into a directory it gives the command, and pushes what
  the command made. The command holds no credential, reaches no forge,
  and needs no model. It uses only what its directory holds: a need for
  more is fixed or relaxed in what it does, never fetched (2).
- **Files in, files out:** a request file in JSON, the repositories as
  git directories, and a result file in JSON, each bounded.
- **The exit code says which:** 0, a candidate, a merge settled, or a
  goal's branch settled; 3, a conflict it could not settle, or a goal's
  close check refused where temper asked for that (4.2); anything
  else, the command's own failure.
- **Deterministic by contract:** the same request gives the same
  candidate's tree, so that a candidate prepared again keeps its keys.

## 2. How a command is run

- **Its argument list:** the command's path, then `prepare`, `key`,
  `pre-merge`, `merge` or `close`, then the request file's path. Its directory is the
  job's directory, and the command's path is relative to it: under
  `home/` for `prepare` and `key`, under the merged repository's name for
  `pre-merge` and `merge`, and under the goal's branch's repository's name for
  `close`.
- **Its environment** is `PATH` from the worker's configuration,
  `HOME` the job's directory, `LANG=C.UTF-8`, `TEMPER_JOB` the job's
  directory. For a close whose job asks for a typed refusal (4.2), it
  adds `TEMPER_CLOSE_REFUSAL=3` and `TEMPER_CLOSE_RESULT_BYTES`, the
  lesser of the spec's result limit and the worker's declared result
  limit, in decimal. For a close whose job asks for an outdated finding
  (4.2), it adds `TEMPER_CLOSE_OUTDATED=3`. Nothing else: no credential,
  no token, no variable of the worker's.
- **Its time** is the project's `prepare_timeout`, or for `pre-merge`, `merge` and
  `close` the hook's time, its `config.toml`'s or ten minutes, cut at
  the hooks' ceiling, the deployment's `forge.hook_timeout_max_ms`, which is the job's deadline
  (`hooks.md`, 2.3), after which it and its children are killed and the
  job fails as the command's failure, but for `pre-merge`, which then
  gives nothing (4.3).
- **Its network** is the worker's containment's (`../domain/worker/README.md`,
  section 8), and a command needs none.
- **Its output:** the worker reads its stdout and stderr to their end.
  Both go to its task's output log, bounded (`../domain/worker/output.md`);
  the end of its stderr is a failure's detail (6), and nothing it prints
  is read as a result.
- **Only what its checkout holds.** A hook uses only what its checkout
  holds, and a need for more is fixed or relaxed, never fetched (the
  user, 2026-11-27). A command's checkout is its directory: its
  repositories' files, history and references, the request and what
  temper wrote beside them, with the programs on its `PATH` and the build
  caches the worker gives it. A command that would need anything else,
  another repository, a reference its checkout lacks or a file from the
  network, has a bug: it is fixed, or it does less, says so and goes on,
  as fabrig's close check does without main's counts (fabrig's
  `tools/pre-pr/design.md`, 4.1). The project's delivery check is bound
  the same way to the run's checkout (`../domain/agent/charter.md`,
  section 4; fabrig's `tools/pre-pr/design.md`, 1). The one hook that
  may use the network is `warm`, which no command of this document is,
  run in a repository's base (`hooks.md`, 2.4).

## 3. The directory

```
<job>/
  request.json           what temper asks
  home/                  the project's home at the pinned revision, read-only
  repos/<name>/          each repository it needs, a git work tree
  result.json            what the command writes
```

- **`repos/<name>/`** for the repository being prepared: checked out at
  the request's `from`, with each member's head fetched as
  `refs/temper/members/<n>`, n from 1 in the landing's order; for each
  upstream the pins name: checked out at its candidate.
- **The command commits in `repos/<name>/`;** temper reads the commits
  `result.json` names from there, each prefix's parent chain containing
  the one below it, the lowest's containing `from`.

## 4. `prepare`

- **`request.json`:** `{"version": 1, "repository": NAME, "main":
  COMMIT, "from": COMMIT, "combine": "merge" | "squash",
  "train_upstream": COMMIT, "hooks": true, "members": [{"number": N,
  "branch": BRANCH, "head": COMMIT, "message": TEXT, "squash": TEXT,
  "head_trailers": true, "combine": "merge" | "squash", "prefix":
  BRANCH}], "upstreams": [{"repository": NAME, "main": COMMIT,
  "candidate": COMMIT}], "gates": [NAME]}`; commits as 40 or 64
  hexadecimal digits, names as the project's settings give them, `main`
  the round's base.
  - **`hooks`,** present, and `true`, where the engine asks temper's own
    prepare to run the repository's hooks on a member whose merge
    conflicts (`../domain/landing-prepare.md`, 1.4), as every request
    of this build's engine does, after `train_upstream` or `combine`. A
    worker of an earlier build ignores it, and a request without it
    reads as `false`, running no hook: `version` stays 1.
  - **`from`** is the commit the round stacks from: `main`, or the last
    prefix the round keeps (`../domain/landing-prepare.md`, 1.1).
  - **`members`** are those the job stacks, in the landing's order,
    each onto the one below and the first onto `from`: `number` its
    number in the landing, from 1; `branch` its own branch; `prefix`
    its branch in the landing, where its prefix is pushed
    (`../domain/landing-prepare.md`, 1.1).
  - **`combine`** is the train's (`../domain/landing-prepare.md`, 1.2, and `../domain/landing-settings.md`, 1.1
    ); a member's own **`combine`**, present only where its share names
    one other than the train's (`../domain/landing-share.md`, 4), is how
    that member alone is combined. A worker of an earlier build ignores
    a member's, and a request without it reads as the train's: `version`
    stays 1. **`train_upstream`** is its upstream's tip as the round read
    it, present only where the train has an upstream: a member whose
    head holds a commit `main` lacks and `train_upstream` holds is
    merged under `squash` too.
  - **`message`** is the commit message temper's own merge gives the
    member, and **`squash`** its squash's, both the member's commit
    message (`../draft/squash-in.md`, section 3), in this order:
    `TITLE`; where the member has a description, a blank line and
    DESCRIPTION; then a blank line and the trailers, a line each:
    first, in `squash` alone, the member's TRAILERS; then `Change: C`,
    `Pull-request: N`, `Head: HEAD` and, where the member's
    change has a goal, `Goal: G`. `squash` carries `Goal` wherever the
    change has a goal; `message` only for a train into its repository's
    main, so that a merge into a goal's branch names no goal's landing
    (`../testing/qa/landings.md`, 4). `message` carries no TRAILERS: a
    merge keeps the member's own commits, and their trailers with them.
    Neither ends in a newline.
  - **`head_trailers`,** present, and `true`, only for a member whose
    producer's words keep no TRAILERS and whose `combine`, its own or
    else the train's, is `squash`: its TRAILERS are its head commit's, which the job reads
    from its checkout (`git-operations.md`, 1.9, `Message`) where it
    squashes the member, and nowhere else. Its squash's message is then
    `squash` with the head's TRAILERS in place of any it holds, composed
    by this section's order and bound, DESCRIPTION cut again where they
    take its room: what `squash` would be had the engine composed it
    with them. A head whose message the read gives none of leaves
    `squash` as it is. A member the job merges reads nothing. A worker
    of an earlier build ignores the field, and a request of an earlier
    engine, without it, reads as `false`: `version` stays 1.
  - **TITLE** is the member's change's title, as its pull request
    carries it, N the pull request's number, C the change's task, G its
    goal's task (the tracked task it serves), and HEAD the member's head
    in hexadecimal at the forge's length.
  - **DESCRIPTION** is the first paragraph of the description the
    change's producer delivered with it, its change result's words: read
    as UTF-8 up to its first invalid byte, each control character a
    space; blank lines and Markdown heading lines (a first non-space
    character `#`) skipped; then its lines up to the next blank line,
    joined, each run of whitespace one space, trimmed; cut to at most
    1,024 bytes, or to the room the bound leaves it (below), at a
    character boundary, a cut one ending in `…`; and
    wrapped at 72 characters at its spaces, a word longer than that on a
    line of its own. A member whose producer delivered no words, or
    whose first paragraph is empty, has none. It never holds a blank
    line, so the trailers are always the message's last paragraph.
  - **TRAILERS** are the member's own: those of the last paragraph of
    its producer's words, or, where the words keep none, of its head
    commit's message: as the job reads it under `head_trailers`, and in
    `squash` as the first page of the round's containment read gave it,
    where that page held the head (`../domain/landing-prepare.md`, 1.2).
    A text's last paragraph is
    what follows its last blank line (a line empty or of whitespace
    alone), blank lines at its end aside. It holds trailers where a
    paragraph comes before it and each of its lines, its trailing
    whitespace trimmed, is `TOKEN: VALUE`: TOKEN one or more ASCII
    letters, digits and hyphens, the first a letter; then a colon and a
    space; VALUE not empty and holding no control character. A last
    paragraph with any other line holds none. They are kept as written,
    trimmed, in their order, a repeated one too, all but those whose
    TOKEN is `Change`, `Pull-request`, `Head` or `Goal` in any ASCII
    case: temper writes those itself, so none is ever doubled. So a look
    request's `Look-request` and `Look-landed`
    (`../client/web/look-requests.md`, 3) reach a goal's branch, and
    main with it. The rest of the change's message, its account among
    it, stays with its head, in its pull request.
  - **The bound:** each message is at most 4,096 bytes, the small
    profile's `checkout.message_bytes`
    (`configuration/limit-settings.md`, 5.2), so it fits every
    checkout's check of it. TITLE, at most 256
    bytes, and temper's own trailers always fit. The member's TRAILERS
    come next: each line whole, in their order, while the message
    without its description fits. DESCRIPTION then takes the room left,
    cut there as at its 1,024 bytes, and is left out where that room
    holds no character beside its `…`. So the description is cut
    first, never a trailer, but where a member's trailers alone pass the
    bound, when its last lines are dropped.
  - **The engine knows a squash** on the landing's branch by its
    `Head: HEAD` line in the message's last paragraph
    (`../domain/landing-prepare.md`, 1.2).
- **temper's own,** where the project names no prepare command: the
  same request, read by the worker itself, with no command run but the
  repository's hooks where `hooks` asks, and the results below with
  `{"combined": [{"member": N, "by": "merge" | "squash", "settled":
  SETTLED}]}` in place of `prefixes`, a member's way as it combined it,
  its prefix pushed by the worker (`../domain/worker/jobs.md`, 2).
  - **SETTLED,** present only for a member whose conflict the hooks
    settled, is `{"with": "branch" | "member", "count": N, "files":
    [PATH], "cut": BOOL}`: the conflict's kind as a conflict's `with`
    gives it, `count` the exact number of files the stack's merge
    left in conflict, which the hooks settled, `pre-merge`'s among
    them, and `files` those paths as the merge names them, cut to fit
    the result's bound, `cut` true when cut.
  - **A result without `settled`,** from a worker of an earlier build
    or of a request without `hooks`, reads as none settled.
- **A conflict** is `{"member": N, "with": "branch" | "member",
  "files": [PATH], "cut": BOOL, "left": REASON}`: the member whose change does not
  apply onto the prefix below, what it conflicts with (`branch`, the
  round's base; `member`, an earlier member alone), and the files,
  `cut` true when the list was cut to its bound. `left`, present only
  where the request asked for the hooks, says why they left it:
  `left` (`merge` exited 3), `none` (no `merge` hook), `failed`,
  `time` (`merge` ran past its time) or `deadline` (the job's clock
  had no room for a hook) (`../domain/worker/jobs.md`, 2). The member is skipped
  and the next stacked on the same prefix. temper resolves a conflict
  with the branch under that member in a workspace of its own, main's
  tip merged into the member's head (`../domain/landing-prepare.md`, 1.2), and
  lets one with a member wait; nothing of the command's directory is
  kept.
- **`result.json`, exit 0,** where at least one member combined:
  `{"prefixes": [{"member": N, "commit": COMMIT}], "conflicts":
  [CONFLICT], "keys": [{"gate": NAME, "key": HEX64}]}`, the prefixes in
  the stack's order, `conflicts` present only where a member was
  skipped, `keys`, the top's, only where the project names a `key`
  command and the command chose to give them here.
- **`result.json`, exit 3,** where none combined: `{"conflicts":
  [CONFLICT]}`, and nothing is pushed.
- **Any other exit,** a missing or malformed result, a prefix absent or
  not on the one below, or a file past its bound: the command's
  failure, the stderr's last `tooling_log_bytes` kept for the landing's
  goals.

### 4.1 `merge`

The merge job's command (`../domain/forge/change/repairs.md`; `../domain/worker/jobs.md`
): it settles the conflicts the project's rules know (a counted
baseline recounted, a generated file made again), with no model.

- **The repository's `merge` hook** (`hooks.md`, 4.2, 4.3 and 5):
  `.temper/hooks/merge` in the merge in progress, a path in the
  repository being merged, run from the merge in
  progress, not from the home: the files it settles and the scripts
  that settle them are that repository's. A command file left in
  conflict is the command's failure, as a hook the worker's check
  refuses is; where there is no hook, in a merge with no
  `.temper/hooks/` among them, the job answers none, its result
  `{"settled":[],"hook":"none"}`, and the change goes to its resolution
  at once, a clean merge being delivered as on exit 0 (`hooks.md`, 4.2).
- **Its directory** holds one repository, the one the job writes, under
  its own name (`<name>/`): checked out at the head being merged into, with the base
  merged in by temper and not committed, git's merge in progress, the
  conflicting files marked and unmerged in the index. Where the
  `pre-merge` hook gave trees, the merge in progress is made from them,
  with the same HEAD and MERGE_HEAD (4.3).
- **`request.json`:** `{"version": 1, "head": COMMIT, "base": COMMIT}`:
  the head merged into, and the commit merged in. The conflicting files
  are the index's (`git diff --name-only --diff-filter=U`), which the
  command reads itself.
- **In a prepare job** (`../domain/landing-prepare.md`, 1.4), at a
  member whose merge conflicts: the same directory and request, the
  head the member's head and the base the prefix below, the merge in
  progress made from them. Its exit and the index it leaves decide, as
  here: exit 0 with nothing unmerged or marked settles the member, and
  temper commits it as the member's prefix by the member's way, its
  first parent the prefix below; anything else leaves it, and fails no
  job. Its `result.json` is read by no one there.
- **What it does:** it edits the conflicting files it knows and stages
  each it settles (`git add`); it never commits, aborts the merge or
  writes another branch. temper commits the tree as the merge, with
  both parents, and pushes it.
  The reference recounts counted baselines and regenerates story A's
  playground log with its focused walk test on the merged tree,
  `SKEIN_CODEGEN_WRITE=1`. It makes again each generated codec module
  its list names (`tools/merge/codecs.txt`: a module's path, then the
  schema texts it is made from, in order, and for a translation module
  its maps file last, `skein/docs/design/data/codec/maps.md`, 7) whose
  schema texts, maps file and generator merged clean, the generator
  being `skein-codegen`'s and `skein-codec`'s crates: it builds
  `skein-codegen`'s command alone and runs it on those texts. It never
  runs the family's drift test, whose world builds the very codec
  crates left in conflict. A module whose schema text, maps file or
  generator conflicts too is left with them
  (`../draft/archive/codec-shape.md`, 6.2). It settles a conflict at a
  journey's recording, page or file printed beside them with the base's
  copy, the landing branch's, or with none where the base holds none,
  deletions and renames among them, since only the journeys' writer
  writes those paths (`../client/journey-writer.md`, 5). Last, and
  only where every file still unmerged is under the directory the
  one-process world's settled image is written to,
  `temper/tests/one-process/golden/settled-current/`, and none is a
  rename into or out of it, it rebuilds that directory whole with the
  image's own test, `upgrade::the_settled_image_matches_the_story`,
  run through the profile that runs its world with its write
  variable, and stages the directory as the test left it, its
  additions, changes and removals, a file one side deleted or renamed
  within it among them: the image is the test's output at the merged
  tree. A run that fails, runs other than exactly that one test,
  outlasts the rule's timer or leaves a conflict marker puts the
  directory back as the merge left it, every process it started
  stopped first, and leaves its files unmerged (fabrig's
  `tools/merge/README.md`; `../draft/archive/settle-while-stacking.md`, 3).
  The kept images beside it, `settled/` and `dev/`, are left to the
  resolution. A generator that is unavailable, fails or
  does not produce a fresh file free of conflict markers leaves the
  file unmerged. The reference's B0 and B1 recordings require captured data
  outside the checkout; without that input they stay unmerged. Any
  other conflicted file is left to the resolution, a file one side
  deleted or renamed among them: the reference keeps
  no list of known reds in its tree, a goal's reds being temper's
  records (`../domain/forge/reds.md`), so a conflicted list a branch
  still carries from before is left as any other.
- **`result.json`, exit 0:** `{"settled": [PATH]}`, no file left
  unmerged: temper commits and delivers the merge (`../domain/worker/jobs.md`
  ). A file left unmerged or still marked fails the delivery, and
  the job with it.
- **`result.json`, exit 3:** `{"settled": [PATH], "left": [LEFT]}`,
  each LEFT a file left unmerged, recorded with what each side did to it
  (*A left file's record*, below): nothing is committed or pushed, and
  the change makes a resolution in a merge in progress of the same
  base, its words carrying this result
  (`../domain/forge/change/repairs.md`); nothing of the job's directory is kept.
- **Any other exit,** or a result missing or past its bound: the
  command's failure, as `prepare`'s. The bound is the merge kind's
  result bound, 512 bytes in the small profile (`../domain/worker/jobs.md`
  ): a command writes the records that fit whole and names what it
  omitted (*Bounded whole*, below).
- **Deterministic by contract,** as `prepare`: the same head and base
  give the same tree and the same result.

**A left file's record** (`../draft/archive/merge-deletions.md`, 1) is a JSON
object of these members, in this order, each present only where its
kind has it. The head is the branch merged into, the index's stage 2,
and the base the commit merged in, stage 3; stage 1 is their merge
base's. A side's history is its commits the other lacks: `BASE ^HEAD`
for the base's, `HEAD ^BASE` for the head's.

| Member | Value |
|---|---|
| `path` | the file's path as the index names it, a JSON string with ASCII output (`\n`, `\"`, `\uXXXX` escaped) |
| `kind` | `modified`, `added`, `deleted`, `renamed` or `unknown` |
| `by` | `head`, `base` or `both`: the side that deleted or renamed the file |
| `from` | the path that side renamed into this one |
| `to` | the path that side renamed this one into |
| `commit` | the first twelve hexadecimal digits of the commit, in that side's history, that deleted or renamed it |

The kind is read from the stages and each side's history, never from a
missing stage alone. For each side, from its history:

- **Removed:** where the side lacks the path the merge base had (the base
  lacks it with stages 1 and 2 alone, the head with 1 and 3), the
  latest commit of its history that removed the path, read without
  rename detection (`git log -1 --diff-filter=D --no-renames`), which
  may be older than the side's tip. Its own diff against its first
  parent, read with rename detection (`git diff-tree -M`), says
  whether it deleted the path or renamed it into another (`to`).
- **Renamed into:** where the side holds the path the merge base
  lacked, the latest commit of its history that added it, read the same
  way, whose own diff pairs it with an older path (`from`).

Then the record's kind:

| What the sides' histories show | `kind` | Its other members |
|---|---|---|
| one side removed it by a deletion; the other holds it, renamed into it by neither | `deleted` | `by`, `commit` |
| one side removed it by a rename (`to`) or renamed another path into it (`from`); the other holds it and renamed nothing into it | `renamed` | `by`, `from` or `to`, `commit` |
| both sides renamed it, into it or away, and neither deleted it or lacks it unexplained | `renamed` | `by` (`both`) |
| all three stages, renamed into by neither side | `modified` | none |
| stages 2 and 3 without 1, renamed into by neither side | `added` | none |
| anything else: a side lacks it and its history shows no commit that removed it, a deletion and a rename meet in it, or another set of stages | `unknown` | none |

So a file the base deleted, which the head appended to, is
`{"path":".temper/known-reds.md","kind":"deleted","by":"base","commit":"0123456789ab"}`,
the commit the base's history removed it in. The command reads all of
this with git commands that write neither the index nor the tree
(`ls-files`, `log`, `diff-tree`), so each file it leaves stays as the
merge left it. The contents its rename detection reads are in the
checkout, brought by the merge that left the conflict
(`git-operations.md`, 1.6), so it reaches no forge. Outside the paths
the journeys' writer alone writes and the settled image's directory,
whose files their writers make again whole, it settles no file one side deleted or renamed: whether
the change still needs it is the resolution's judgement
(`../domain/forge/change/repairs.md`).

**Bounded whole.** The result is at most the merge kind's result bound
with its newline. The command puts `left`'s records first, in the
index's path order, then `settled`'s paths in that order, each whole or
not at all: within each list, the first that does not fit is omitted,
and every one after it. Where any is omitted, the result ends with
this member, N and M the counts omitted and `read` how a resolution
reads them in its checkout, where HEAD is the head and MERGE_HEAD the
base:

```
"more":{"left":N,"settled":M,"read":"git status --short; git log --name-status --diff-filter=DR HEAD...MERGE_HEAD"}
```

The result is compact JSON, no spaces between its tokens, and its members are
`settled`, `left` and `more`, in that order, `left` absent when empty
and `more` absent when nothing was omitted. Where a `pre-merge` hook
ran, the job's result carries its member first, which the worker
writes, not the command (4.3).

**Carried, never parsed.** The worker and the engine carry the result
as bytes within its bound (`../domain/worker/jobs.md`), into the
resolution's words; no reader parses its members, so its form moves
no version, and a project's command that writes paths alone in `left`
still runs. The record is for the resolution's agent to read.

temper writes the merge request exactly as
`{"version":1,"head":"HEAD","base":"BASE"}`, without spaces, in that member
order. Each commit is lowercase hexadecimal, 40 digits for SHA-1 and 64 for
SHA-256. The catch-up commit carried by bytes parameter 16 uses that same
text form; another form refuses the change's start (2026-11-04).

### 4.2 `close`

The close job's command (`../domain/forge/branches-closer.md`, 1; `../domain/worker/jobs.md`
): it settles, with no model, what a goal leaves in its branch once
every change of it has ended, before the goal's landing takes the branch
into its base. fabrig's settles the goal's in-flight status entries
(fabrig's `DESIGN.md`, section 2); another project's may settle what it
keeps of a goal's work in its own files.

- **The repository's `close` hook** (`hooks.md`, 4.2, 4.3 and 5):
  `.temper/hooks/close` at the goal's branch's tip, a path in the goal's
  branch's repository, as the merge command is: the
  files it settles and the scripts that settle them are that
  repository's. A hook the worker's check refuses is the command's
  failure; where there is no hook, in a tip with no `.temper/hooks/`
  among them, the job answers none, its result
  `{"settled":[],"hook":"none"}`, which the engine takes as settlement
  with nothing settled (`hooks.md`, 4.2).
- **Its directory** holds one repository, the one the job writes, under
  its own name (`<name>/`): checked out at the goal's branch's tip, on
  the close change's own branch made there, clean, nothing staged. That
  repository is writable on every attempt, a fresh job's on its
  change's release too (`../domain/forge/change/repairs-releases.md`,
  1); a checkout with none or several
  writable fails the job, naming each repository it saw and whether it
  could write it (`../domain/worker/jobs.md`).
- **`request.json`:** `{"version": 1, "goal": G, "changes": [{"task": N,
  "landed": BOOL}]}`: the goal's task number, and each change of the
  goal's tree whose landing branch is the goal's branch, by task number,
  ascending, `landed` true where it ended done having landed into the
  branch and false where it ended otherwise (cancelled, failed, or done
  with no change). temper writes it exactly so, without spaces, in that
  member order, `true` and `false` as JSON writes them:
  `{"version":1,"goal":7,"changes":[{"task":9,"landed":true},{"task":12,"landed":false}]}`.
- **What it does:** it edits the files it settles and stages each
  (`git add`); it never commits, never writes another branch, and never
  reaches a forge. temper commits the tree as it left it, with one parent, the
  tip, its message `Settle goal G's status`, and pushes it as the close
  change's head; an unchanged tree is no commit.
- **fabrig's, on a tag:** a tag naming no change of the request,
  another goal's or one of another form, is kept: its entry stays as it
  is, the command succeeds, and its result lists the tag as kept, within
  the bound and counted past it (fabrig's `tools/close/README.md`). A tag
  followed by sentence punctuation (`[in flight: change 161].`) is a tag
  all the same: its entry is deleted when its change landed, and
  otherwise the tag alone goes, with the space before it, the
  punctuation staying.
- **A close may check what it settles,** as fabrig's `.temper/hooks/close`
  does: it settles, then runs pre-PR's close check over the staged tree
  (`tools/pre-pr/design.md`, 4.1). The check's verdict is the close's:
  passed, refused by the goal's own failures, or not judged, the check
  having broken (`../draft/archive/whose-red.md`, 3.1), or having found the goal
  outdated for main's published counts.
- **`result.json`, exit 0:** `{"settled": [PATH]}`, the files it staged,
  in index order, cut to the kind's result bound with `"more": N` as
  `merge`'s are (4.1). Nothing staged with exit 0 is success: the close
  change ends with no change (`../domain/forge/change/README.md`, 1).
- **`result.json`, exit 3, refused,** only where the command's
  environment holds `TEMPER_CLOSE_REFUSAL=3`: the goal's branch was
  checked and refused,
  `{"refused":{"head":H,"tree":T,"base":B,"counts":C,"failures":[NAME],"more":N}}`.
  H is the commit the job's checkout was at, the goal's branch's tip it
  settled; T the tree it checked, the settled one; B the base it compared
  with, `null` without one; C the commit of `refs/temper/counts` whose
  counts it judged against, `null` where it read none there; each NAME a
  failure of the goal's own, as the check names it, in the check's order.
  It is compact JSON with ASCII escapes, members in that order, within
  the bound `TEMPER_CLOSE_RESULT_BYTES` names, including its newline.
  The names that fit are kept whole and the rest counted in `more`,
  absent when none is omitted, as `merge`'s are (4.1, *Bounded whole*).
  Without a whole decimal bound of at least 512 the close check uses 512.
  The requester decided on 2026-11-27 to carry more names where both ends
  hold them and still place closes on workers declaring 512. The worker
  reads within its declared bound. Nothing is committed or pushed.
  The job finishes, spending no try, and the close change holds at once
  on the refusal (`../domain/forge/change/repairs-releases.md`, 1).
- **`result.json`, exit 3, outdated,** only where the command's
  environment holds `TEMPER_CLOSE_OUTDATED=3`: the goal's branch could
  not be judged against main's published counts,
  `{"outdated":{"head":H,"why":W}}`. H is the commit the job's checkout
  was at; W `window`, the branch holding none of the commits the counts
  cover, or `ancestry`, its checkout's ancestry too incomplete to tell.
  It is compact JSON, members in that order, ending in a newline, and
  replaces the settlement's result; nothing is committed or pushed. The
  job finishes, spending no try, and the close change ends with no
  change, for its closer to catch the goal up from main
  (`../domain/forge/change/repairs-releases.md`, 1). A close that sees
  `TEMPER_CLOSE_REFUSAL=3` alone writes no finding: it breaks, as below.
- **Any other exit,** a signal, the hook's time or the job's deadline
  passed, a fault of the hooks' `config.toml` (`hooks.md`, 2.3), or a
  result missing or past its bound: the command's failure, the check broke, its stderr's
  last `tooling_log_bytes` kept. The job fails in the run's own class and
  is tried again within its tries; past them the close change holds, its
  words naming the check, not the goal's changes, and escalates to the
  goal (`../domain/forge/change/repairs-releases.md`, 1).
- **Asked for at both ends.** `request.json` stays version 1, since a
  command of an earlier build refuses any other. The engine asks for the
  refusal in the close job's spec, which only a worker whose layout keeps
  the ask is sent (`wires.md`, 8; `../domain/worker/jobs.md`, 2), and
  that worker sets `TEMPER_CLOSE_REFUSAL=3` (2). Workers whose layouts lack
  the result limit still take the ask and use the 512-byte fallback. A
  command that doesn't see the refusal ask exits as before, so a refusal never reaches a build that would
  read a finished close with nothing pushed as one with nothing to
  settle. The outdated finding is asked for the same way, in the spec's
  `outdated`, which the worker turns into `TEMPER_CLOSE_OUTDATED=3`;
  but a worker whose layout lacks that field keeps the spec without it
  (`wires.md`, 8), so its close runs with the command not told, and
  breaks as before.
- **Checked against its attempt.** The engine takes a finished close as a
  refusal only when its job asked for one, its result is `refused`, its
  `head` is the commit that job's checkout started at, and nothing was
  pushed; as an outdated finding, only on the same terms with the result
  `outdated`, its `why` one of the two; as settlement it takes only
  `settled`, none's `{"settled":[],"hook":"none"}` among them. Any other
  finished result is the command's failure. The engine knows the commit, not the
  tree settlement makes of it; the close is deterministic by contract,
  so the commit and the job's fixed request give the tree.
- **Deterministic by contract,** as `merge`: the same tree and request
  give the same staged tree, and a second run over its own commit stages
  nothing.

### 4.3 `pre-merge`

The merge job's hook before git's merge (`hooks.md`, 2.1): it may give
the trees the merge is made from, so that the merge carries what the
project's own tools know how to carry, as fabrig's carries an edit to
where a split moved its section (fabrig's `tools/citations/README.md`).
It needs no model, as `merge`.

- **Its command:** the repository's `.temper/hooks/pre-merge`, found in
  the merge job's checkout at the head, before anything is merged
  (`hooks.md`, 4.3). A repository without `.temper/hooks/` has none, and
  no setting names one (`hooks.md`, 5). A merge job runs it, and so
  does a prepare job at a member whose merge conflicts, with the
  member's head as the head and the prefix below as the commit merged
  in, its result read as here (`../domain/worker/jobs.md`, 2, kind 1):
  a resolution's merge in progress is made without it (`hooks.md`, 7).
- **Its directory** is the merge job's (4.1), its repository checked out
  at the head, clean, with nothing merged. Before the hook runs, the
  worker fetches the contents of the commit merged in's tree and of each
  of their merge bases' trees (`git-operations.md`, 1.15), so the hook
  reads the three trees' files, the head's checked out, and every commit
  and tree of the history from its checkout. Other contents of the
  history may be missing, and its git fetches nothing
  (`git-operations.md`, 1.13). A failure of that fetch is the job's, as
  a failure of the merge's own fetch is, tried again within its tries.
- **`request.json`** is the merge's (4.1), written by the worker before
  the hook runs: `{"version":1,"head":"HEAD","base":"BASE"}`, the head
  merged into and the commit merged in. The hook finds their merge base
  itself.
- **What it writes:** git objects in its repository, as git writes them
  from the checkout (`git write-tree`, `git hash-object -w`): the trees
  it gives and the objects they reach. It leaves the work tree, the
  index, HEAD and every reference as it was given them, and a scratch
  tree it needs is its own, removed before it exits. Whatever it leaves,
  the worker checks the head out again, clean (`git-operations.md`,
  1.5), before the merge, and removes `result.json` once it has read it,
  so the merge command meets nothing of the hook's.
- **`result.json`, exit 0:**
  `{"head":"TREE","base":"TREE","merge_base":"TREE","said":"TEXT"}`: the
  head's tree, the commit merged in's and their merge base's, each a
  tree object's id in lowercase hexadecimal of the repository's width,
  40 or 64 digits, and TEXT what the hook did, for the job's result
  (below). temper then merges the trees (`git-operations.md`, 1.6):
  git's merge of the commit merged in's tree into the head's, the merge
  base's tree as their base, its merge in progress left as any merge's
  is, with HEAD the head and MERGE_HEAD the commit merged in. So the
  merge's commit keeps its real parents, and the job goes on as 4.1
  says: the merge command settles what it knows, and the change's
  resolution takes what is left.
- **`result.json`, exit 3:** `{"said":"TEXT"}`: the hook gives nothing,
  TEXT saying why, and the merge is made as without the hook.
- **Its form:** compact JSON, these members in this order, TEXT a JSON
  string with ASCII output (`\n`, `\"`, `\uXXXX` escaped), as 4.1's
  paths are, the whole at most the merge kind's result bound with its
  newline (`../domain/worker/jobs.md`, 2).
- **Anything else gives nothing:** any other exit or a signal, a result
  missing, past its bound or of another form, a tree id that names no
  tree, trees git's merge can't make (`Broken`), the hook's time run out
  (`hooks.md`, 2.3), a hook `hooks.md`, 2.2 refuses, or a fault of its
  `config.toml`. The worker then makes the merge as without the hook,
  from the head checked out clean, and says why (below). None of these
  fails the job or spends a try, so a hook before the merge never leaves
  a merge worse than none would.
- **No hook, as before:** where the checkout at the head holds no
  `.temper/hooks/pre-merge`, nothing is fetched for it, the merge is
  made as before, and the job's result carries no member for it.
- **The job's result says what it gave.** Where the hook was found, the
  merge job's result, the merge command's or none's
  `{"settled":[],"hook":"none"}` (4.1; `hooks.md`, 4.2), carries
  `"pre-merge":"TEXT"` as its first member, written by the worker after
  the result's opening `{`, reading nothing else of it, so the result is
  still carried and never parsed (4.1). TEXT is the hook's on exit 0 and
  3, and otherwise the worker's:
  - ``hook `.temper/hooks/pre-merge`: exit N``, or ``: signal N``, its
    error output's tail going to the worker's log line for the job;
  - ``hook `.temper/hooks/pre-merge`: ran past its N s``;
  - ``hook `.temper/hooks/pre-merge`: WHY``, WHY a refused hook's, as
    `hooks.md`, 4.3 words it (`not executable`), or the `config.toml`
    fault's line (`hooks.md`, 2.3);
  - ``hook `.temper/hooks/pre-merge`: result: WHY``, WHY
    `missing or past its bound`, as a job's result read words it
    (`../domain/worker/jobs.md`, 4), or `not its form`;
  - ``hook `.temper/hooks/pre-merge`: its trees did not merge``.

  TEXT is cut at a character, its end `...`, so that the whole result
  stays within the merge kind's result bound; where not even
  `"pre-merge":"...",` fits, the member is left out. The worker's log
  line for the job names TEXT too.
- **Deterministic by contract,** as `merge`: the same head and base give
  the same trees and the same TEXT, so a job tried again makes the same
  merge.

## 5. `key`

- **Run** inside a prepare job, after `prepare`, when the project names
  both and `prepare` gave no key for a gate; or alone, as a key job, at
  a candidate the forge's rebase made (`../domain/worker/jobs.md`).
- **`request.json`:** `{"version": 1, "repository": NAME, "gate": NAME,
  "commit": COMMIT}`, with `repos/<name>/` checked out at the commit.
- **`result.json`, exit 0:** `{"key": HEX64}`: 32 bytes the command
  derives from all its gate reads, the gate's tree among them. temper
  takes it as the key, under the gate's name and repository (6.1 of
  `../domain/landing.md` holds otherwise).

## 6. Bounds

`request.json` and `result.json` at most `tooling_file_bytes` each, a
merge job's and a close job's within their kinds' bounds
(`../domain/worker/jobs.md`);
`files`, `settled` and `left` at most `conflict_files`, each a path
within a branch name's bounds; members and upstreams within the landing's limits. Each is a
limit of the worker's jobs (`../domain/worker/jobs.md`).

## 7. Open questions

- **The worker's `PATH` and its jobs' limits as configuration:** section
  2's `PATH` and section 6's limits have no member of the worker's
  (`configuration/worker.md`, section 1) and no override (`configuration/limits.md`). The first kind built, `merge`, keeps them the
  profile's constants, so they stay open until a deployment needs
  another.
- **A command's own network:** a command needs none (2), so a worker
  could give it none, holding the rule by containment rather than by the
  command alone. Default: the worker's containment, the rule the
  command's to keep.
- **A train's request near its job's spec bound:** a member's `squash`
  may hold up to 4,096 bytes with its TRAILERS (4), so a train of five
  members, each with trailers near that bound, passes the prepare
  kind's 16,384-byte spec (`../domain/worker/jobs.md`, 2), and its job
  is not made, as for any request past it. A change's trailers are a
  few lines, so none has come near it; a bound on a train's trailers
  together would settle it should one.
- **A resolution from the merge job's tree:** a resolution starts from a
  merge in progress made afresh (4.1), so its agent settles again what
  the command settled, its checks recounting a baseline. Handing it the
  job's tree would need the job's directory kept, or its unfinished
  merge saved, which no workspace does yet.

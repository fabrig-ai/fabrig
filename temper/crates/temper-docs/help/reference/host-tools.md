# Host tools

Kind: reference

Temper's host tools: uses, effects, offers, and whole inputs.

Use only your run's list.
Optional unless required; bounds inclusive. Names in parentheses: Shared forms.

File, pull-file, compare cap: min(`core.call_answer_bytes` minus tool name,
agents' `declared.tool_payload`). Oversize compares refuse. Refusals give bound
(unknown checks unnamed; forge if figureless), exact size or bytes read,
and recovery.

`max_bytes`: raw prefix, no offset. Cuts incomplete; keep `[file truncated]`,
size and recovery if room. Metadata too large: shorten paths or raise limits.
Oversize pull-file pages keep paths if room; mark omitted vs absent contents.
List head/base dirs for missing paths. Read at head/base commits (resolve base
separately). Page for more files.

## finding

Defer until {answer}, {task} or {at} (epoch ns). read_docs host-tools.

A write.
Offered where the run's charter names the delegate family and its authority holds it.

- `act`: one of `file|hand|route|backlog|drop|repair|blame|escalate|defer|list|show`; required. The act.
- `kind`: one of `qa|flake|red|review|feedback`. Finding kind.
- `severity`: one of `low|medium|high`. Severity.
- `area`: text. Area name.
- `title`: text. Finding title.
- `body`: text. Finding body.
- `number`: integer. Finding number.
- `why`: text. Why hand, move blame or defer: one line of 1 to 200 UTF-8 bytes.
- `until`: object. Required for defer: one of answer, task or at.
  - `answer`: integer >=1. Answer to an open question you asked.
  - `task`: integer >=1. End of this task.
  - `at`: integer >=0. Unix-epoch nanoseconds, at most six hours ahead.
- `numbers`: array. For repair and escalate: 1 to 16 distinct finding numbers, oldest first.
- `words`: text. Repair's words: 1 to 4,096 UTF-8 bytes.
- `way`: text. Repair way; omit for triager's.
- `answered`: integer >=1. Optional for repair: the answered escalation number.
- `question`: text. Required for escalate: one line of 1 to 400 UTF-8 bytes.
- `choices`: array. Required for escalate: 2 to 6 choices, each one line of 1 to 120 UTF-8 bytes. Put the recommended choice first.
- `context`: text. Optional for escalate: 1 to 4,096 UTF-8 bytes; no line starts with Saw:, Choice:, Findings: or Group: plus a space.
- `noun`: text. Required for escalate: the group noun, one line of 1 to 64 UTF-8 bytes.
- `phrase`: text. Optional for escalate: the group phrase, one line of 1 to 180 UTF-8 bytes.
- `repair`: integer [0, 5]. Optional for escalate: zero-based index of the choice that starts a repair.
- `because`: one of `class|decision`. Required for escalate: class if repair was refused by project classes; decision if asking for a person's judgment.
- `commit`: text. Blame's landing: 40 or 64 lowercase hex digits; omit for none.
- `goal`: integer. Goal task.
- `reason`: text. Why drop it.
- `state`: text. State filter.
- `mine`: boolean. Only mine.

## red

A red is a failure a goal's branch carries that no live change owns. record: key at why; end: key why; list

A write.
Offered where the run's charter names the delegate family and its authority holds it.

- `act`: one of `record|end|list`; required. The act.
- `key`: text. Failure key.
- `at`: text. 40 or 64 lowercase hex digits of the check's base.
- `why`: text. Why record or end it.

## follow

Read or act on follows.

A write.
Offered where the run's charter names the delegate family and its authority holds it.

- `act`: one of `start|hold|skip|merge|list|show`; required. Act.
- `follow`: integer [1, 4294967295]. Follow number.
- `commit`: text. Queued hash.
- `commits`: array. Queue order.
- `reason`: text. Why.

## decided

May you decide for your person? Act only if decided; else see how to ask.

A write.
Offered where the run's charter names the control family and its authority holds it.

- `question`: text; required. Max 400B.
- `options`: array; required. Max 120B each.
- `took`: integer [0, 5]; required. 0-based.
- `why`: text; required. Max 400B.
- `kind`: one of `wording|retry|implementation|tests|dependency|departure|money|irreversible|rules|other|findings`; required. Class.
- `paths`: array. Repo-relative; 1-256B each.
- `under`: integer [1, 20]. Item with words for this kind, in the work classes (project classes if no way).
- `answers`: integer >=1. Your copy chat's open work question.

## start

Start a way your grant names, or a recipe your work delegates, as your brief lists them; hear what happened.

A write.
Offered where the run's charter names the delegate family and its authority holds it, to a standing role or a run in a way's work.

- `words`: text. Complete brief. First line: a title for a person.
- `batch`: array. All or none, in order. Use either words or batch. Each entry takes this same form without `batch`, with `words` required.
- `repository`: text. owner/name.
- `way`: text. Way in your grant; omit for default.
- `into`: integer >=1. Person only; use temper ctl work start --into.
- `ci`: boolean. Require CI for base landings.
- `up_to_date`: boolean. Require up-to-date base landings.
- `approvals`: array. Base approvals. (`approvals`).
- `priority`: integer >=0. Lower first.
- `deadline`: integer >=1. Seconds from this call, within your grant.
- `recipe`: text. Delegated recipe; omit if only one.
- `advisor`: boolean. True: a reads-only advisor, without a recipe.
- `agree`: boolean. Ask your requester to agree the plan first.
- `name`: text. Batch name.
- `after`: array. IDs or names.
- `merge`: text. Commit.
- `repairs`: text. Commit.
- `producer`: integer >=1. Charter.
- `llm`: object. Model choices.
- `questions`: text. none or up. (`questions`).

## goal

Track one goal from a way, or only for work to agree first (set agree) or a read-only survey. For a repository change, call change.

A write.
Offered only to runs declared it by a previous build.

- `way`: text. Role: way named in your grant.
- `ci`: boolean. Role: CI for base landings.
- `up_to_date`: boolean. Role: up to date for base landings.
- `approvals`: array. Role: base approvals. Empty for none. (`approvals`).
- `recipe`: text. Delegated agent recipe, not for advisors.
- `words`: text; required. Complete brief.
- `advisor`: boolean. Only from a goal: survey, change nothing.
- `agree`: boolean. Ask the requester to agree first.

## change

Write a change, open a pull request, check and merge it; hear what happened.

A write.
Offered only to runs declared it by a previous build.

- `way`: text. Standing role only: start a way named in your grant.
- `ci`: boolean. Standing role only: require CI for base landings, within your grant.
- `up_to_date`: boolean. Standing role only: require up-to-date base landings, within your grant.
- `approvals`: array. Standing role only: approvals for base landings, within your grant. Empty for none. (`approvals`).
- `recipe`: text. Delegated change recipe in a way; omit if only one.
- `words`: text. Change's complete brief.
- `repository`: text. owner/name; omit if sole writable.
- `name`: text. A name for after.
- `landing`: text. goal/name; omit: held goal/base.
- `branch`: text. mine: goal into base; omit: a new. (`branch`).
- `merge`: text. Catch-up: 40/64 hex commit.
- `after`: array. Task IDs/earlier names.
- `producer`: integer >=1. Producer charter; omit: forge default.
- `llm`: object. producer/review:{main:{model,effort,speed},sub_agents:[{model,effort,speed}]}; speed by name or standard.
- `changes`: array. Batch: put all options inside each item.
  - `way`: text. Standing role only: start a way named in your grant.
  - `ci`: boolean. Standing role only: require CI for base landings, within your grant.
  - `up_to_date`: boolean. Standing role only: require up-to-date base landings, within your grant.
  - `approvals`: array. Standing role only: approvals for base landings, within your grant. Empty for none. (`approvals`).
  - `recipe`: text. Delegated change recipe in a way; omit if only one.
  - `words`: text; required. Change's complete brief.
  - `repository`: text. owner/name; omit if sole writable.
  - `name`: text. A name for after.
  - `landing`: text. goal/name; omit: held goal/base.
  - `branch`: text. mine: goal into base; omit: a new. (`branch`).
  - `merge`: text. Catch-up: 40/64 hex commit.
  - `after`: array. Task IDs/earlier names.
  - `producer`: integer >=1. Producer charter; omit: forge default.
  - `llm`: object. producer/review:{main:{model,effort,speed},sub_agents:[{model,effort,speed}]}; speed by name or standard.
  - `repairs`: text. Red landing's 40/64 hex merge commit.
  - `questions`: text. up, none; omit: project setting. (`questions`).
- `repairs`: text. Red landing's 40/64 hex merge commit.
- `questions`: text. up, none; omit: project setting. (`questions`).

## delegate

Batch direct delegates within authority. tracked {priority}: lower first.

A write.
Offered where the run's charter names the delegate family and its authority holds it.

- `batch`: array; required. The tasks: each with executor, spec, contract, authority; optionally deadline_seconds, tracked, dependencies, wake, llm.
  - `executor`: object; required. {kind: agent, charter}, {kind: procedure, connector, code}, {kind: person, person} or {kind: role, role}.
    - `kind`: one of `agent|procedure|person|role`; required.
    - `charter`: integer >=0.
    - `connector`: integer >=0.
    - `code`: integer >=0.
    - `person`: integer >=0.
    - `role`: integer >=0.
  - `spec`: object; required. (`spec`).
  - `contract`: object; required. Report: words; change: connector,change_kind,words; verdict: choices.
    - `kind`: one of `report|change|verdict`; required.
    - `words`: integer >=0. The most bytes the answer may hold. A person's or a role's report: at least 256; a question to a person takes 4096.
    - `connector`: integer >=0.
    - `change_kind`: integer >=0.
    - `choices`: array.
      - `code`: integer >=0; required.
      - `words`: integer >=0; required.
  - `authority`: object; required. Whole: restate every member you keep. (`authority`).
  - `deadline_seconds`: integer >=1. It must end this many seconds after it is made. Give this or authority.budget.deadline; with neither, it ends with you.
  - `tracked`: object. Track it as a goal at this priority, the lower first. Leave it out for an untracked task. (`tracked`).
  - `dependencies`: array.
    - `kind`: one of `batch|existing`; required.
    - `number`: integer >=0; required.
  - `wake`: object. (`wake`).
  - `llm`: object. main {model, effort, speed}: effort optional, speed optional by name or standard; subagents and account optional. (`llm`).
  - `symbolic_grants`: array. (`grants`).

## amend

Amend a live delegate at its spec revision within authority. Omitted parameters remain; lists replace. Authority and instructions are whole.

A write.
Offered where the run's charter names the control family and its authority holds it.

- `target`: integer >=1; required. The delegate's number.
- `revision`: integer >=0. The spec revision you last read. Leave it out only to change a tracked delegate's priority alone.
- `amendment`: object; required. The reason, which its live run hears, and what changes: tracked, instructions, spec, authority, dependencies, wake, llm.
  - `reason`: text; required. What the delegate's live run hears, unless new instructions replace it.
  - `tracked`: object or string. {priority} tracks it as a goal, the lower first; untracked stops tracking it.
    - Alternative: object. (`tracked`).
    - Alternative: one of `untracked`.
  - `instructions`: text. Its own instructions, whole; empty leaves it none.
  - `spec`: object. (`spec`).
  - `authority`: object. Whole: restate every member you keep. A deadline is budget.deadline. (`authority`).
  - `dependencies`: array. The whole list of the existing tasks it waits on.
  - `wake`: object. (`wake`).
  - `llm`: object. main {model, effort, speed}: effort optional, speed optional by name or standard; subagents and account optional. (`llm`).

## mark_read

Record words your task keeps unread, once a spec or a note you wrote holds them.

A write.
Offered where the run's charter names the message family and its authority holds it.

- `messages`: array; required. Unrecorded message numbers.

## message

Send words, ask or answer. Defer by asker + question or exact holding subject; one until and a 1-200 byte, one-line reason.

A write.
Offered where the run's charter names the message family and its authority holds it.

- `target`: integer >=1. Task; for defer, the asker.
- `form`: one of `words|question|answer|defer`; required. Defer a question or a holding; answer a question.
- `words`: text; required. Defer: reason, 1 to 200 bytes on one line.
- `question`: integer >=1. Question ID for answer or defer.
- `until`: object. Defer only: exactly one condition.
  - `answer`: integer >=1. Answer to this question.
  - `task`: integer >=1. End of this task.
  - `at`: integer >=0. Unix-epoch wall nanoseconds.
- `holding`: text. Defer only: the exact subject from What you hold, in place of target and question.

## cancel

Cancel a live delegate and every task below it, with a reason.

A write.
Offered where the run's charter names the control family and its authority holds it.

- `target`: integer >=1; required. The delegate's number.
- `reason`: text; required. Why it is cancelled.

## measure

Lift a procedure hold for one fresh check. No placed or uncertain holds.

A write.
Offered where the run's charter names the control family and its authority holds it.

- `target`: integer >=1; required. Held delegate number.
- `revision`: integer >=0; required. Last-read hold revision.

## release

Release a held delegate, naming its hold revision. One a party's hold holds is theirs to release: propose it.

A write.
Offered where the run's charter names the control family and its authority holds it.

- `target`: integer >=1; required. The held delegate's number.
- `revision`: integer >=0; required. The hold's revision, as you last read it.
- `again`: boolean. For an effect held uncertain alone: true makes it again, false does not.

## introduce

Give two referenced tasks references to each other, so each can message the other.

A write.
Offered where the run's charter names the message family and its authority holds it.

- `left`: integer >=1; required. Task number.
- `right`: integer >=1; required. Other task.

## subscribe

Hear of a referenced task held/ended, or a timer once/periodically. Returns subscription number.

A write.
Offered where the run's charter names the subscribe family and its authority holds it.

- `kind`: one of `task|timer`; required. task or timer.
- `target`: integer >=1. task: task number.
- `held`: boolean. task: hear when held; omit: false.
- `result`: boolean. task: hear result; omit: true.
- `at`: integer >=0. timer: Unix-epoch wall nanoseconds.
- `period`: integer >=1. timer: repeat interval, nanoseconds; omit: once.

## unsubscribe

Remove one of your subscriptions.

A write.
Offered where the run's charter names the subscribe family and its authority holds it.

- `subscription`: integer >=1; required. The subscription's number, as subscribe answered it.

## decide

Decide a proposal waiting for you: accept it, reject it with a reason, or pass it up to the holder above.

A write.
Offered where the run's charter names the decide family and its authority holds it.

- `proposer`: integer >=1; required. The proposing task's number.
- `proposal`: integer >=1; required. The proposal's number among its proposer's.
- `decision`: one of `accept|reject|pass`; required. accept, reject or pass.
- `reason`: text. Why; required to reject.

## decide_escalation

Decide a held descendant's escalation: release it, reject it with a reason, or pass it up to the holder above.

A write.
Offered where the run's charter names the decide family and its authority holds it.

- `task`: integer >=1; required. The held task's number.
- `revision`: integer >=1; required. Its hold's revision, as you last read it.
- `decision`: one of `release|reject|pass`; required. release, reject or pass.
- `reason`: text. Why; required to reject.

## propose

Ask holder beyond authority.

A write.
Offered where the run's charter names the propose family and its authority holds it.

- `action`: one of `batch|effect|amend|widen|release`; required. Act.
- `task`: integer >=1. amend/widen/release: task.
- `revision`: integer >=0. amend: spec; release: hold.
- `hold`: integer >=1. release: party's hold; await its owner.
- `batch`: array. delegate's batch.
- `amendment`: object. amend's amendment.
- `authority`: object. Whole authority.
- `reason`: text; required. Why.
- `as_holder`: boolean. batch: accepter holds them.
- `repository`: object. effect: effect_forge.repository.
- `resource`: object. effect: effect_forge.resource.
- `write`: object. effect: effect_forge.write.

## withdraw

Withdraw one of your pending proposals.

A write.
Offered where the run's charter names the decide family and its authority holds it.

- `proposal`: integer >=1; required. The proposal's number, as propose answered it.

## note

Write or revise a note; headline required only for your Now (one line, at most 80 characters).

A write.
Offered where the run's charter names the note family and its authority holds it.

- `scope`: object; required. {kind}: deployment; project:+project; goal:+project,goal; resources:+project,connector,pattern.
- `description`: text; required. What a search reads.
- `headline`: text. Your Now only (required): status in one line of at most 80 characters.
- `body`: text; required. New text or range replacement; for a Now, the rest after its headline.
- `records`: array. Words recorded once written: message numbers.
- `references`: array. Task numbers.
- `name`: integer >=1. Revise: name; omit: new.
- `recalled`: integer >=1. Revision read.
- `first`: integer >=1. With name,recalled,remove: first line (1-based); remove=0 past end appends.
- `remove`: integer >=0. With first: lines removed; 0 inserts.
- `join`: boolean. With first,remove: join preceding line without newline.

## recall

Recall a note by its name, or search the descriptions of the notes in some scopes, a page at a time.

A read.
Offered where the run's charter names the recall family and its authority holds it.

- `kind`: one of `name|search`; required. name, by its name; search, by words in scopes.
- `name`: integer >=1. For name: the note's name.
- `scopes`: array. For search: the scopes, each as note's scope.
- `query`: text. For search: the words.
- `page`: integer >=0. The page, from 0; 0 when absent.

## subscribe_forge

Hear forge news: landings on a branch, CI on heads, pull request state, or comments and reviews on an issue or pull request.

A write.
Offered where the run's charter names the subscribe family and its authority holds it.

- `topic`: object; required. {kind,repository?}: owner/name|{forge,repository}, else sole readable; landings+branch,ci+head,pull/participation+number
- `own_change`: integer >=1. For landings: your change task's number; its own landing does not wake you.
- `paths`: array. For landings: a landing wakes you when it changes one of these paths, or a file below one.

## effect_forge

Make one write on an adopted repository through the forge's connector: an issue, a comment or a status, among the forge's writes.

A write.
Offered where the run's charter names the effect family and its authority holds it.

- `repository`: object; required. The repository, as {forge, repository}: the forge's number and the repository's.
- `resource`: object; required. What it writes on: {kind: repository}, {kind: pull, number}, {kind: issue, number} or {kind: branch, segments}.
- `write`: object; required. {kind: create_issue, key, title, body}, {kind: post, number, key, body} or {kind: status, commit, context, check}.

## read_task

Specs/results; from=next. For an answer: durable question numbers and answerers.

A read.
Offered where the run's charter names the read family and its authority holds it.

- `task`: integer >=1; required. Task number.
- `field`: one of `specification|result`. Specification or result; omit for live state.
- `from`: integer >=0, 0 when absent. Byte offset from next; default 0.

## settings

Read settings: no members gives inventory; setting, revision or history selects one. Long answers continue from an offset.

A read.
Offered where the run's charter names the settings family and its authority holds it.

- `setting`: object. One setting's whole value, named as a settings file names it.
  - `kind`: text; required. The setting's kind. (`kind`).
  - `number`: integer [1, 4294967295]. Number; template-goal: its template's. Omit for rules/welcome/agents/limit kinds/unnumbered project settings.
  - `project`: integer [1, 4294967295]. Project settings: required; landing-rule: optional, absent=deployment; charter-words/template-goal/welcome: none.
- `revision`: integer [1, 4294967295]. Alone, that revision's record: its items and who decided it. With a charter, the charter as that held revision has it.
- `history`: object. A page of the revisions, the newest first.
  - `before`: integer [1, 4294967295]. The page before this revision; the newest page when absent.
- `from`: integer [0, 4294967295]. Where to go on in the answer's text: the offset after next: on its last line; 0 when absent.

## propose_settings

Propose whole settings from items/note revision; owner acceptance makes a revision. Keep your document separate.

A write.
Offered where the run's charter names the settings family and its authority holds it.

- `against`: integer [1, 4294967295]; required. The newest revision you read. A proposal against an older one is stale, and you hear the newest.
- `reason`: text; required. Why; the owners read it.
- `note`: object. {name, revision}: goal note work: settings with {items:[...]}; build a few KB per write with first/remove/join.
  - `name`: integer >=1; required.
  - `revision`: integer [1, 4294967295]; required.
- `items`: array. The changes, at most one per setting. Supply exactly one of items or note.
  - `setting`: object; required. The setting, named as a settings file names it.
    - `kind`: text; required. The setting's kind. (`kind`).
    - `number`: integer >=1. Number; template-goal: its template's. Omit for rules/welcome/agents/limit kinds/unnumbered project settings.
    - `project`: integer [1, 4294967295]. Project settings: required; landing-rule: optional, absent=deployment; charter-words/template-goal/welcome: none.
  - `set`: any value. Its whole new value, as a settings file holds it; forge-charter takes a charter number. Read the setting first.
  - `edit`: one of `reset|removed`. In place of set: reset, to follow its default again, or removed, no longer offered.
  - `remove`: boolean. true instead of set or edit: withdraw the setting.
  - `reset`: boolean. true instead of set or edit: follow its default.

## read_models

Models a sub-agent may run on beyond the offer's named ones; from=next.

A read.
Offered where a run may give a sub-agent a model beyond its charter's named ones.

- `from`: integer [1, 4294967295]. Model number from next; omit to start at the first.

## read_forge

Repository reads; forge.client.rows/answer_bytes bounded. Compare names only; file by path. Each what: read_docs host-tools.

A read.
Offered where the run's charter names the read family and its authority holds it.

- `what`: one of `branch|branches|compare|file|protection|settings|collaborators|permission`; required. Read to make; each what below lists its required and optional members.
- `repository`: text. owner/name; omit or empty for the project's one.
- `branch`: text. Branch name; omit or empty for the default branch. file: read at its head unless commit.
- `prefix`: text. Nonempty name prefix, as temper/; longer reads fewer.
- `before`: text. Earlier commit: 40 or 64 lowercase hex digits.
- `after`: text. Later commit: 40 or 64 lowercase hex digits.
- `commit`: text. Commit id: 40 or 64 lowercase hex digits. file: omit to read at branch's head.
- `path`: text. File or directory path; dot or empty for root.
- `max_bytes`: integer [1, 4294967295]. Raw prefix or log bytes; default: read limit. Leave room for metadata and escaping (up to 4x); cuts are incomplete.
- `page`: integer [1, 4294967295], 1 when absent. Page from 1; default 1. Next page uncut; same page and skip if cut.
- `user`: integer [1, 18446744073709551615]. Forge user's id; permission names their login.
- `what=branch`: requires none; takes repository, branch.
- `what=branches`: requires prefix; takes repository, prefix.
- `what=compare`: requires before, after; takes repository, before, after.
- `what=file`: requires path; takes repository, path, commit, branch, max_bytes.
- `what=protection`: requires none; takes repository, branch.
- `what=settings`: requires none; takes repository.
- `what=collaborators`: requires none; takes repository, page.
- `what=permission`: requires user; takes repository, user.

## read_issues

Issues and pulls; forge.client.rows/answer_bytes bounded. Advance page; if cut, same page/skip. Each what: read_docs host-tools.

A read.
Offered where the run's charter names the read family and its authority holds it.

- `what`: one of `items|item|pull|pull_for|reviews|remarks|pull_files`; required. Read to make; each what below lists its required and optional members.
- `repository`: text. owner/name; omit or empty for the project's one.
- `since`: integer [0, 18446744073709551615], 0 when absent. Items updated at or after this time in nanoseconds; default 0.
- `page`: integer [1, 4294967295], 1 when absent. Page from 1; default 1. Next page uncut; same page and skip if cut.
- `item_kind`: one of `issue|pull`. issue or pull alone; both when absent.
- `number`: integer [1, 18446744073709551615]. Issue or pull number.
- `comment`: integer [0, 18446744073709551615], 0 when absent. Comments after this id; default 0.
- `branch`: text. Branch name; pull_for: the branch it merges from.
- `base`: text. Branch it merges into.
- `skip`: integer [0, 4294967295], 0 when absent. Rows of page already read; default 0.
- `review`: integer [1, 18446744073709551615]. Review id from read_issues what=reviews.
- `commit`: text. Commit id: 40 or 64 lowercase hex digits.
- `what=items`: requires none; takes repository, since, page, item_kind.
- `what=item`: requires number; takes repository, number, comment.
- `what=pull`: requires number; takes repository, number.
- `what=pull_for`: requires branch, base; takes repository, branch, base.
- `what=reviews`: requires number; takes repository, number, page, skip.
- `what=remarks`: requires number, review; takes repository, number, review, page, skip.
- `what=pull_files`: requires number, commit; takes repository, number, commit, page, skip.

## read_ci

Checks, statuses and job logs; forge.client.rows/answer_bytes bounded. Statuses by page; logs by max_bytes. Each what: read_docs host-tools.

A read.
Offered where the run's charter names the read family and its authority holds it.

- `what`: one of `checks|job|statuses`; required. Read to make; each what below lists its required and optional members.
- `repository`: text. owner/name; omit or empty for the project's one.
- `commit`: text. Commit id: 40 or 64 lowercase hex digits.
- `run`: integer [1, 18446744073709551615]. Run id from read_ci what=checks or what=statuses; never a link's run number.
- `job`: integer [0, 18446744073709551615]. Job id from read_ci what=checks or what=statuses; never a link's job index.
- `attempt`: integer [0, 4294967295]. Attempt from read_ci what=checks or what=statuses; may be 0 on Forgejo.
- `max_bytes`: integer [1, 4294967295]. Raw prefix or log bytes; default: read limit. Leave room for metadata and escaping (up to 4x); cuts are incomplete.
- `page`: integer [1, 4294967295], 1 when absent. Page from 1; default 1. Next page uncut; same page and skip if cut.
- `what=checks`: requires commit; takes repository, commit.
- `what=job`: requires commit, run, job, attempt; takes repository, commit, run, job, attempt, max_bytes.
- `what=statuses`: requires commit; takes repository, commit, page.

## read_ways

How work runs: what=ways now, copy judges your copy's saved head, take gives a stock way's or charter's files it lacks; from=next.

A read.
Offered where the run's charter names the read family and its authority holds it.

- `what`: one of `ways|copy|take`; required. ways: how work runs now; copy: your copy's saved head judged; take: name's files your copy lacks.
- `name`: text. For take: a gallery way's name, or a deployment charter's.
- `from`: integer >=0. Byte offset after next:; default 0.

## read_docs

Read pages: {topic,from} gives text then next: OFFSET or end; {search} finds sections holding every word.

A read.
Offered to every run but an asking one.

- `topic`: text. Page, e.g. index.
- `from`: integer >=0. Offset after next:; default 0.
- `search`: text. Up to 8 words, all required.

## see

Read temper by address, as your person, in your project: its work, changes, settings, proposals, pages and files. Each answer ends with what to read next.

A read.
Offered to an asking run, where its authority holds the asking family.

- `address`: text; required. One line, as your instructions list addresses: settings charter 1, help, more TOKEN.

## document

Keep this chat's one document: write it whole first, its first line # TITLE; then append a section, or replace the one under the same ## heading.

A write.
Offered to an asking run, where its authority holds the asking family.

- `action`: one of `write|append|replace`; required. write: the whole document; append: a section at its end; replace: the section under body's first ## heading.
- `body`: text; required. Markdown: the whole document, or one section beginning with its ## heading.

## remember

Keep a line about your person across their chats, only when they ask: add one, or change or drop one by its number. Each answer is the whole list.

A write.
Offered to an asking run, where its authority holds the asking family.

- `action`: one of `add|change|drop`; required. The memory act.
- `line`: integer [1, 4294967295]. The line's number, for change and drop.
- `text`: text. One line, at most 120 bytes.

## Shared forms

### authority

- `tools`: integer >=0; required. The tool families, as a bit set.
- `grants`: array; required. (`grants`).
- `delegation`: object; required.
  - `kinds`: array; required.
    - `kind`: one of `agent|procedure|role`; required.
    - `number`: integer >=0; required.
  - `tasks`: integer >=0; required.
  - `depth`: integer >=0; required.
- `budget`: object; required.
  - `spend`: integer >=0; required.
  - `deadline`: integer >=0. Wall-clock nanoseconds since the Unix epoch.
- `notes`: integer [0, 255]; required.
- `note_resources`: array.
  - `connector`: integer >=0; required.
  - `pattern`: object; required.
    - `segments`: array; required.
    - `terminal`: text; required. (`terminal`).
    - `last`: text; required.

### wake

- `words`: object; required. (`words`).
- `notices`: object; required. (`words`).
- `news`: object; required. (`words`).
- `results`: one of `never|each|last_or_failure`; required.
- `questions`: boolean; required.
- `answers`: boolean; required.
- `timers`: boolean; required.

### llm

- `main`: object; required. (`main`).
- `subagents`: array. (`main`).
- `account`: integer >=0.

### spec

- `words`: text; required.
- `parameters`: array. {name, kind: number, value}, {name, kind: bytes, value} or {name, kind: resource, connector, resource}.
  - `name`: integer >=0; required.
  - `kind`: one of `number|bytes|resource`; required.
  - `value`: any value.
  - `connector`: integer >=0.
  - `resource`: integer >=0.
- `inputs`: array.

### grants

- `connector`: integer >=0; required.
- `kind`: integer >=0; required.
- `segments`: array; required.
- `terminal`: text; required. (`terminal`).
- `last`: text; required.

### kind

one of `charter|template|policy|rules|model|worker|provider|limits|temper-limits|landing-rule|forge-charter|template-goal|project-policy|project-questions|charter-words|follow|dependency|project-areas|project-triager|welcome|agents`.

### approvals

- `role`: any value or integer; required.
- `people`: integer [1, 16]; required.

### words

- `kind`: one of `never|immediate|batch`; required.
- `count`: integer >=0.
- `age`: integer >=0. Nanoseconds.

### main

- `model`: integer [0, 255]; required.
- `effort`: integer [0, 255].
- `speed`: text.

### tracked

- `priority`: integer [0, 4294967295]; required.

### questions

one of `none|up`.

### terminal

one of `exact|open`.

### branch

one of `mine`.

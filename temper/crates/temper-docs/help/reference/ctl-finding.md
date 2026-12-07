# temper ctl finding

Kind: reference

Findings: file, read, hand on and triage them.

## finding list

```
finding list --project PROJECT [--state new|routed|backlog|dropped|claimed] [--mine] [--goal TASK] [--milestone TASK]
  --project PROJECT: a project's name or number; required. The project
  --state new|routed|backlog|dropped|claimed: one of new, routed, backlog, dropped or claimed; optional. Only this state
  --mine: a switch. Findings held by you or a role you hold, and acceptances asked of you
  --goal TASK: a number; optional. Blamed on this goal; not with --milestone, --state or --mine
  --milestone TASK: a number; optional. Blamed on this milestone's goals; not with --goal, --state or --mine
Read a project's areas, triager and findings, newest first
Prints: Each area's NAME owner OWNER, held by HOLDER: WORDS, the triager, then P/N, state, kind, severity, area or -, holder, delivery or -, and title per finding; cleared rows end with cleared by TIER run N
--json: the record findings.
Key: none.
Reads the findings subject once. At most 128 findings; a cut is marked.
--goal and --milestone take neither each other nor --state or --mine.
--json rows carry proof, proof_why, delivery, goal, reason and cleared, null where absent.
```

## finding show

```
finding show FINDING
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
Read one finding whole
Prints: Its line, proof and why, claim, acceptance and evidence, filer, filing time, holding if held by a task, last hand-off's why, goal and drop reason, blame and its landings, clearing, body and any repair outlook
--json: the record finding.
Key: none.
FINDING is P/N, P the project's name or number.
```

## finding file

```
finding file --project PROJECT --kind qa|flake|red|review|feedback [--severity low|medium|high] [--area AREA] TEXT FILE [--proof runs|test|person] [--why WHY] --key KEY
  --project PROJECT: a project's name or number; required. The project
  --kind qa|flake|red|review|feedback: one of qa, flake, red, review or feedback; required. What kind of finding
  --severity low|medium|high: one of low, medium or high; optional. medium when absent
  --area AREA: text, at most 1048576 bytes; optional. The area's name; the triager's when absent
  TEXT (title): text, at most 1048576 bytes, or - to read stdin; required. Its title, 1 to 200 bytes
  FILE (body): a file, at most 4096 bytes; required. Its body, at most 4096 bytes; - reads stdin
  --proof runs|test|person: one of runs, test or person; optional. The kind's default when absent
  --why WHY: text, at most 1048576 bytes, or - to read stdin; optional. Why depart from the default, one line of 1 to 200 bytes
File a finding, held by its area's owner or the triager
Prints: filed: P/N, held by HOLDER
--json: the record finding_filed.
Key: --key KEY, required.
An unknown area exits 2 naming the project's areas.
```

## finding hand

```
finding hand FINDING --area AREA TEXT --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  --area AREA: text, at most 1048576 bytes; required. The area's name in the project
  TEXT (why): text, at most 1048576 bytes, or - to read stdin; required. Why, 1 to 200 bytes
Hand a finding on to an area's owner, with why
Prints: handed: P/N, held by HOLDER
--json: the record finding_handed.
Key: --key KEY, required.
Only its holder or a project owner hands it on. Its new owner hears why.
```

## finding route

```
finding route FINDING --goal TASK --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  --goal TASK: a number; required. The live goal's task number
Route a finding to a live goal of its project
Prints: routed: P/N
--json: the record finding_routed.
Key: --key KEY, required.
The goal hears it. Only the holder or a project owner may triage.
```

## finding backlog

```
finding backlog FINDING --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
Put a finding in the backlog
Prints: backlog: P/N
--json: the record finding_backlog.
Key: --key KEY, required.
Only its holder or a project owner may triage.
```

## finding drop

```
finding drop FINDING REASON --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  REASON (reason): text, at most 1048576 bytes, or - to read stdin; required. Why, 1 to 400 bytes
Drop a finding and keep the reason
Prints: dropped: P/N
--json: the record finding_dropped.
Key: --key KEY, required.
Only its holder or a project owner may triage. Its issue, if any, closes with the reason.
```

## finding repair

```
finding repair FINDING... TEXT [--answered ESCALATION] [--way NAME] --key KEY
  FINDING (findings): P/N: a project name or number, then a finding number; repeated, at most 16. One to sixteen findings of one project, each named once
  TEXT (words): text, at most 1048576 bytes, or - to read stdin; required. The repair's words, 1 to 4096 bytes
  --answered ESCALATION: a number; optional. The escalation whose answer chose this repair
  --way NAME: text, at most 1048576 bytes, or - to read stdin; optional. The way to start; otherwise the triager's default
Start a repair for findings of one project
Prints: repair started for P/N, P/M: task G
--json: the record finding_repaired.
Key: --key KEY, required.
Only the holder or a project owner may triage. A refusal prints its words, exit 2.
```

## finding blame

```
finding blame FINDING --landing COMMIT TEXT --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  --landing COMMIT: text, at most 1048576 bytes; required. The landing's full commit, 40 or 64 hex digits
  TEXT (why): text, at most 1048576 bytes, or - to read stdin; required. Why, 1 to 200 bytes
finding blame FINDING --none TEXT --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  --none: a switch. Blame no landing
  TEXT (why): text, at most 1048576 bytes, or - to read stdin; required. Why, 1 to 200 bytes
Move a finding's blame to a landing or to no landing
Prints: blamed: P/N on landing COMMIT (its first twelve digits), or blamed: P/N on no landing
--json: the record finding_blamed.
Key: --key KEY, required.
Name exactly one of --landing and --none. Only the holder or a project owner may triage. A refusal prints its words, exit 2.
```

## finding escalate

```
finding escalate FINDING... --question TEXT [--choice TEXT]... [--context TEXT] --noun TEXT [--phrase TEXT] [--repair N] --because class|decision --key KEY
  FINDING (findings): P/N: a project name or number, then a finding number; repeated, at most 16. One to sixteen findings of one project, each named once
  --question TEXT: text, at most 1048576 bytes; required. The question, one line of 1 to 400 bytes
  --choice TEXT: text, at most 1048576 bytes; repeated, at most 6. Two to six choices, recommended first; each one line of 1 to 120 bytes
  --context TEXT: text, at most 1048576 bytes; optional. Context, 1 to 4096 bytes
  --noun TEXT: text, at most 1048576 bytes; required. The group's noun, one line of 1 to 64 bytes
  --phrase TEXT: text, at most 1048576 bytes; optional. The group's phrase, one line of 1 to 180 bytes
  --repair N: a number from 1 to 6; optional. The choice that starts a repair, numbered from 1
  --because class|decision: one of class or decision; required. Class after a class refusal, decision when you choose to ask
Ask a person to decide what to do with findings of one project
Prints: escalation E made for P/N, P/M
--json: the record finding_escalated.
Key: --key KEY, required.
Only the holder can escalate. Context lines must not start with "Saw: ", "Choice: ", "Findings: " or "Group: ". A refusal prints its words, exit 2.
```

## finding proof

```
finding proof FINDING PROOF WHY --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  PROOF (proof): one of runs, test or person; required. runs, test or person
  WHY (why): text, at most 1048576 bytes, or - to read stdin; required. Why, one line of 1 to 200 bytes
Change a finding's proof, with why
Prints: proof changed: P/N
--json: the record finding_proof_changed.
Key: --key KEY, required.
Only its holder or a project owner changes the proof, and not once claimed or closed.
```

## finding accept

```
finding accept FINDING --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
Accept a claimed finding's fix and close the finding
Prints: accepted: P/N
--json: the record finding_accepted.
Key: --key KEY, required.
Only the party asked or a project owner may answer an acceptance.
```

## finding reject

```
finding reject FINDING TEXT --key KEY
  FINDING (finding): P/N: a project name or number, then a finding number; required. P/N: the project's name or number and its finding number
  TEXT (why): text, at most 1048576 bytes, or - to read stdin; required. Why, one line of 1 to 200 bytes
Reject a claimed finding's fix and send it back to its owner
Prints: rejected: P/N, back to HOLDER
--json: the record finding_rejected.
Key: --key KEY, required.
Only the party asked or a project owner may answer an acceptance.
```

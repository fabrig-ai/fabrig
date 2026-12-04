# The gallery of ways

Kind: reference

Examples of ways, defaults, the floor's settings and standing roles' grants a project can choose to use.

## land

Kind: a way.

Land what you and the chat made when you accept it, after CI and with no review since you were there.

### `.temper/ways/land.toml`

```
# .temper/ways/land.toml: Land this, the chat's own change
format = 1
headline = "Land what you and the agent made"
line = "The change you made together, checked by CI, lands in main."
start = "land"
takes = ["diff"]

[tasks.land]
executor = "change"
into = "base"
producer = "handed"
gates = []                                      # no review: you were there
landing = { ci = true, up_to_date = true }

[reaches]                                       # present and empty: everything asks, as Pair's did
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy land
```

## change

Kind: a way.

Describe a change, have an agent build it, and land it after review and CI.

### `.temper/ways/change.toml`

```
headline = "Change"
line = "Describe a change. One agent writes it, another reviews it, and temper lands it."
start = "change"
takes = ["words", "documents"]

[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review"]
landing = { ci = true, up_to_date = true }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"

[reaches]
wording = "decide"
retry = "decide"
implementation = "ask"
tests = "decide"
dependency = "ask"
departure = "ask"
findings = "ask"

[[reaches.narrow]]
kind = "findings"
words = "routine repairs after landing"
class = "decide"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy change
```

## goal

Kind: a way.

Build one goal on its own branch and land it when done.

### `.temper/ways/goal.toml`

```
headline = "Goal"
line = "Build one goal on its own branch and land it when done."
start = "goal"
takes = ["words", "documents"]

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[reaches]
wording = "decide"
retry = "decide"
implementation = "ask"
tests = "decide"
dependency = "ask"
departure = "ask"
findings = "ask"

[[reaches.narrow]]
kind = "findings"
words = "routine repairs after landing"
class = "decide"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy goal
```

## milestone

Kind: a way.

Design first, then build each goal on its own branch and land the branch when the goal is done.

### `.temper/ways/milestone.toml`

```
headline = "Milestone"
line = "Design first. Each goal is built on its own branch and lands when done."
start = "milestone"
takes = ["words", "documents"]

[tasks.milestone]
executor = "gathering"
gathers = "goal"

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[reaches]
wording = "decide"
retry = "decide"
implementation = "ask"
tests = "decide"
dependency = "ask"
departure = "ask"
findings = "ask"

[[reaches.narrow]]
kind = "findings"
words = "routine repairs after landing"
class = "decide"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy milestone
```

## owner-approved-milestone

Kind: a way.

Land each goal's branch on an owner's approval and ask for more approvals at a milestone's start if needed.

### `.temper/ways/owner-approved-milestone.toml`

```
format = 1
headline = "Design first; each goal lands when an owner approves it"
start = "milestone"

[tasks.milestone]
executor = "gathering"
gathers = "goal"

[tasks.goal]
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1, freshness = "clean" }] }
delegates = { change = { at_most = 40 } }

[tasks.goal.executor]
agent = "goal"                      # the goal charter whole: designer on its first run, coordinator after
model = "claude-opus-5-5"
effort = "xhigh"

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = ["review"]
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer", model = "gpt-6.2-sol", effort = "high" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy owner-approved-milestone
```

## docs-fast-lane

Kind: a default of ways.toml.

Skip CI when a change touches only documentation; wait for it on all other changes.

### `.temper/ways.toml`

```
format = 1
offer = ["change", "milestone"]

[[defaults.sets]]
name = "docs"
patterns = ["**/*.md", "docs/**"]

[defaults.landing.base]
ci = false                          # ways leave ci out, and inherit this
up_to_date = true

[[defaults.rules]]
sets = ["docs"]
unless_only = true
ci = true
```

### `.temper/ways/change.toml`

```
headline = "Change"
line = "Describe a change. One agent writes it, another reviews it, and temper lands it."
start = "change"
takes = ["words", "documents"]

[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review"]
landing = { up_to_date = true }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"

[reaches]
wording = "decide"
retry = "decide"
implementation = "ask"
tests = "decide"
dependency = "ask"
departure = "ask"
findings = "ask"

[[reaches.narrow]]
kind = "findings"
words = "routine repairs after landing"
class = "decide"
```

### `.temper/ways/milestone.toml`

```
headline = "Milestone"
line = "Design first. Each goal is built on its own branch and lands when done."
start = "milestone"
takes = ["words", "documents"]

[tasks.milestone]
executor = "gathering"
gathers = "goal"

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { up_to_date = true }
delegates = { change = {} }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[reaches]
wording = "decide"
retry = "decide"
implementation = "ask"
tests = "decide"
dependency = "ask"
departure = "ask"
findings = "ask"

[[reaches.narrow]]
kind = "findings"
words = "routine repairs after landing"
class = "decide"
```

### `settings.json`

```
{
  "items": [
    {
      "setting": {
        "kind": "landing-rule",
        "project": 1,
        "number": 1
      },
      "set": {
        "pattern": {
          "segments": [
            "6272616e6368"
          ],
          "last": {
            "open": ""
          }
        },
        "enforce": true,
        "ci": false,
        "up_to_date": true,
        "gates": [
          {
            "number": 1,
            "blocking": true,
            "freshness": "clean"
          }
        ],
        "approvals": []
      }
    }
  ]
}
```

Write these defaults in `.temper/ways.toml` in the project's home and land them with the two way files above.
Copy any missing stock charters from your deployment (temper help ctl-charter).
The floor must stop requiring CI for the default to take effect.

Replace project number 1 in the settings file with your project's number and propose the settings to its owners. The reason is optional.

```
temper ctl DIR settings propose FILE REASON --against REVISION --key KEY
```

## sensitive-paths

Kind: the floor's settings.

Require two owners' approvals for changes touching these paths, whatever the way.

### `settings.json`

```
{
  "items": [
    {
      "setting": {
        "kind": "project-classes",
        "project": 1
      },
      "set": {
        "items": [
          {
            "kind": "wording",
            "class": "decide"
          },
          {
            "kind": "retry",
            "class": "decide"
          },
          {
            "kind": "tests",
            "class": "decide"
          },
          {
            "kind": "implementation",
            "class": "ask"
          },
          {
            "kind": "dependency",
            "class": "ask"
          },
          {
            "kind": "departure",
            "class": "ask"
          },
          {
            "kind": "findings",
            "class": "ask"
          },
          {
            "kind": "findings",
            "words": "routine repairs after landing",
            "class": "decide",
            "act": "repair"
          }
        ],
        "sets": [
          {
            "number": 2,
            "name": "auth",
            "patterns": [
              "auth/**",
              ".temper/hooks/**"
            ]
          }
        ]
      }
    },
    {
      "setting": {
        "kind": "landing-rule",
        "project": 1,
        "number": 2
      },
      "set": {
        "pattern": {
          "segments": [
            "6272616e6368"
          ],
          "last": {
            "open": ""
          }
        },
        "enforce": true,
        "ci": false,
        "up_to_date": false,
        "gates": [],
        "approvals": [
          {
            "role": 0,
            "people": 2,
            "freshness": "clean"
          }
        ],
        "sets": [
          2
        ]
      }
    }
  ]
}
```

Keep these settings outside the project files.
A project that accepts that a landing may change this requirement can instead write a `[[defaults.rules]]` rule with `sets` in `.temper/ways.toml`.

Replace project number 1 in the settings file with your project's number and propose the settings to its owners. The reason is optional.

```
temper ctl DIR settings propose FILE REASON --against REVISION --key KEY
```

## second-opinion

Kind: a way.

Keep the usual review and add a second review for data safety, with its own charter.

### `.temper/ways/second-opinion.toml`

```
format = 1
headline = "Two reviews: the usual one and one for data safety"
start = "change"

[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review", "safety"]
landing = { ci = true, up_to_date = true }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"

[tasks.safety]
executor = { agent = "data-safety-reviewer", model = "claude-opus-5-5", effort = "xhigh" }
contract = "verdict"
lens = "data safety"
freshness = "exact"
```

### `.temper/charters/data-safety-reviewer.md`

```
+++
format = 1
settings = "reviewer"
+++
Review the change for data safety alone: what it stores, migrates, deletes or exposes. Read the changes at the named head and judge whether existing data survives and stays private. In your verdict, say what would lose or expose data and what to change. You only read: never edit, push or run anything.
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy second-opinion
```

## hotfix

Kind: a way.

Go straight into the landing branch, first in line, with decisions made now and told after, but still wait for CI.

### `.temper/ways/hotfix.toml`

```
format = 1
headline = "A fix, fast: first in line, decided now, told after"
start = "change"

[tasks.change]
executor = "change"
into = "base"
producer = "build"
priority = 0
gates = []
landing = { ci = true, up_to_date = true }

[tasks.build]
executor = { agent = "implementer", model = "gpt-6.2-sol", effort = "high", speed = "ultrafast" }
contract = "change"

[reaches]
wording = "decide"
retry = "decide"
tests = "decide"
implementation = "decide"
dependency = "decide"
departure = "decide"
findings = "decide"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy hotfix
```

## night-batch

Kind: a way.

Run small goals on a cheaper model at low priority, landing them in turns of up to four.

### `.temper/ways/night-batch.toml`

```
format = 1
headline = "A batch of small goals, landing together in turns"
start = "batch"

[tasks.batch]
executor = "gathering"
gathers = "goal"

[tasks.goal]
executor = { agent = "goal", model = "claude-sonnet-5-5", effort = "medium" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
priority = 900
deadline = 259200
gates = []
landing = { ci = true, up_to_date = true }
share = { with = ["night-batch"], at_most = 4, combine = "squash" }
delegates = { change = { at_most = 10 } }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer", model = "gpt-6.2-sol", effort = "medium" }
contract = "change"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy night-batch
```

## careful-newcomer

Kind: a way.

Wait for the person who asked on every decision, even when they are away.

### `.temper/ways/careful-newcomer.toml`

```
format = 1
headline = "Everything asks you first"
start = "change"

[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review"]
questions = "up"
landing = { ci = true, up_to_date = true }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"

[reaches]
wording = "must-ask"
retry = "must-ask"
tests = "must-ask"
implementation = "must-ask"
dependency = "must-ask"
departure = "must-ask"
findings = "must-ask"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy careful-newcomer
```

## standing-triage

Kind: a standing role's grant.

Let a standing triager start Change and propose milestones to its person.

### `grant`

```
Ways: change, milestone
```

Use `temper ctl role start` with one `--way` flag per name in the grant.
The grant is part of the role's words, not a repository file.

## one-landing-milestone

Kind: a way.

Keep a milestone on its own branch, catch up after each landing, and land it whole on an owner's approval.

### `.temper/ways/one-landing-milestone.toml`

```
# .temper/ways/one-landing-milestone.toml
format = 1
headline = "One big landing: goals gather on the milestone's branch"
start = "milestone"

[tasks.milestone]
executor = "gathering"
gathers = "goal"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
catch_up = "after-each-landing"
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1, freshness = "clean" }] }

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "parent"
gates = ["review"]
landing = { ci = true, up_to_date = true }
delegates = { change = { at_most = 40 } }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
```

Copy the way into the project's home repository and land the files.

```
temper ctl DIR way copy one-landing-milestone
```

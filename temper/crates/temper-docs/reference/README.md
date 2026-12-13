# The reference's settings

`settings.json`, `room.json` and `landing.json` are the
reference's profile (`../../../docs/design/protocol/configuration/reference.md`), applied
over the stock as `temper help configure` says. They stay out of the binary:
what a deployment runs until an owner applies them is the stock, and the
Ask temper chat derives the reference from its description
(`../../../docs/design/draft/configuring.md`, 8.1). What follows stays out of it too.

The engine's and application's limit figures are `limits` and `temper-limits`
settings over the stock, not deployment-document members
(`../../../docs/design/protocol/configuration/limit-settings.md`, 2 and 8). The
reference's in-process checks supply them typed through
`temper-limits-fixtures::reference_over`; the document fragment `limits.json`
is not part of this profile. A change's question bound,
`forge.change_policy.questions`, remains 4, a separate box prerequisite.

## The merge job's programs

The repository supplies `.temper/hooks/merge` and `.temper/hooks/close`;
`landing.json` sets neither job command. The merged tree must contain the
executable merge hook and `tools/merge/merge.py`, plus each tree's recount
script. The hook runs `python3`; the Python command and its recounts run
`git`. Install both on each worker under `/usr/local/bin`, `/usr/bin` or
`/bin`: a job's fixed `PATH` is `/usr/local/bin:/usr/bin:/bin`, independent
of the box unit's PATH and the runner's path. An interactive shell's Python or git under a
user's tool directory alone is insufficient. The job runs from its
workspace root, its repository under its own name; `request.json` and
`TEMPER_JOB` are absolute paths when the process runs
(`../../../docs/design/protocol/tooling.md`, 2 and 4.1).

## A call's room

The reference takes a payload of 63,740 bytes and output of 48,000 tokens,
the fallback in `../../../docs/design/protocol/configuration/settings-output.md`, 1. Its agent's
measured largest turn is 18,431,850 bytes. The stock derives its carriers
from that turn and payload; `room.json` holds only the agent's and worker's
figures, not engine or application overrides. If an existing deployment pins
turn carriers to earlier figures, run `temper-engine upgrade --check` against
a checkpoint with the new binary before switching. Remove obsolete pins to
let the defaults track the agent, or update the specific overrides the check
names.

At the stock first start, before starting work, apply the deployment’s `agents`
setting as an owner. Retain its other figures, set `declared.tool_payload` to
`room.json`’s `agent.tool_payload`, and each endpoint’s and the fallback’s `output`
to `agent.output`. `temper ctl DIR settings show agents --json` reads the whole
current value; `temper help settings` explains applying a whole setting value.
The box keeps its accepted bytes in the data directory’s `agents.setting`.


Restart on the same directories. The generated and pinned agent configuration
now takes the accepted setting and the engine limits settings.

`root.journal.run_bytes` bounds a run's stored policy, a charter's whole
policy and parts among it. The stock's bound and the reference's typed figure
are both 65,536 bytes, admitting the charters its overlays make over the stock. A charter's `turns`, its `time` and the run's
spend must fit the bounds a worker advertises, or no host takes its tasks
(`../../../../jig/crates/jig-domain-fleet/src/needs.rs`, `charter_shortfall`
and `shortfall`).

Apply `settings.json` after that start, in the order below. Its charter models
require the reference agent's output allowance, also the stock's 48,000. No charter's spend, period or time changes.

## Authority for the reference charters

Installing charters alone grants no task authority. The reference overlays the
stock's charters 5 and 2 with its fields and no text; its runs read the stock's words. Widen the rules ceiling,
policy 1's ceiling and the creator-role authority before starting a goal in the project's way.

Required: delegate 1, message 2, control 4 (`amend`, `cancel`, `release`, `decided`),
decide 8 (`decide`, `decide_escalation`), propose 16, note 128, recall 256,
forge reads 512. Stock tools 3975 include note 128 and settings 1024;
widening gives tools 3999.
Writes need goal and project note scopes, bits 1 and 2: notes 3.

`ROLE`: creator role (stock owner 0). `PROJECT`: existing project number.
Preserve budgets, grants, other fields and granted bits:

```sh
temper ctl DIR settings show rules --json > reference-rules.json
temper ctl DIR settings show policy 1 --json > reference-policy.json
cat > reference-authority.json <<'JSON'
{"tools": [8, 16, 128, 256], "notes": [1, 2],
 "kinds": [{"charter": 5},
           {"procedure": 2}, {"procedure": 6}, {"job": 3}, {"job": 4}, {"role": 0}]}
JSON
cat > reference-authority.jq <<'JQ'
def grant($bits):
  reduce $bits[] as $bit (.;
    if ((. / $bit | floor) % 2) == 0 then . + $bit else . end);
def widen:
  .tools |= grant($required[0].tools)
  | .notes |= grant($required[0].notes)
  | .delegation.kinds |= (. + $required[0].kinds | unique | map(select(. != {"charter": 13})));
.items |= map(
  .set.ceiling |= widen
  | if .setting.kind == "rules" then .
    else (.set.roles[] | .authority.delegation.kinds) |= map(select(. != {"charter": 13}))
      | (.set.roles[] | select(.number == $role) | .authority) |= widen
    end)
JQ
jq -s '{items: map({setting, set: .value})}' reference-rules.json reference-policy.json > reference-input.json
jq --slurpfile required reference-authority.json --argjson role ROLE -f reference-authority.jq reference-input.json > FILE
```

Expect: widened rules and policy 1 in `FILE`. The stock's
delegation already holds coordinator charter 5, change procedure 2,
goal closer procedure 6, merge job 3, close job 4 and person role 0.
The widening takes out the standing role's charter 13, which the
reference's work never starts, and keeps each kind once. Its ceiling
keeps twenty-two executor places. Apply the overlays first, offering these families.
Size tasks, depth and spend (temper help budget).

Policy 1 affects future projects. Existing projects need project-policy.
If its current policy equals policy 1 just read:

```sh
jq --argjson project PROJECT '{items: [{setting: {kind: "project-policy", project: $project}, set: .value}]}' reference-policy.json > reference-project.json
```

For a customized project, use its saved whole current `project-policy` settings item
in `reference-project.json` as `{"items": [...]}`, preserving all fields.
Widen its ceiling and creator role; combine:

```sh
jq --slurpfile required reference-authority.json --argjson role ROLE -f reference-authority.jq reference-project.json > reference-project-settings.json
jq -s '{items: [.[].items[]]}' FILE reference-project-settings.json > reference-settings.json
mv reference-settings.json FILE
```

Apply through `temper help configure`, step 3, as owner of both scopes. Tools need their bits at task,
project and deployment; notes also need scope bits. Existing tasks do not gain
widened authority automatically; moving revisions only changes charters.
Instead, amend or allot their authority explicitly, or start anew.

Afterwards, remove `FILE`, `reference-*.json` and `reference-authority.jq`.

## The case project's landing rule

Put rule 1 in the case project's home repository, in `.temper/landing.toml`,
and land it like any change to the home. It applies to `main` alone, in place
of the stock's rule 1 over every branch, whose CI and up-to-date requirements
would hold merges into goal branches. As in this repository's `.temper/landing.toml`, put this
first among the `[[rules]]` (use `format = 1` for a new file):

```toml
[[rules]]
pattern = { segments = ["branch"], last = "exact", value = "main" }
enforce = true
ci = true
up_to_date = true
```

See [A rule](../../../docs/design/protocol/landing-file.md#3-a-rule).

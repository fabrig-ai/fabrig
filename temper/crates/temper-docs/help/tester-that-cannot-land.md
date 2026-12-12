# A tester that cannot land

Kind: recipe

Run tests under a tester's own charter and report findings for another task to fix.

## Goal

An agent runs and writes tests under its own charter and reports what it finds, landing nothing; another task's change lands any fix.

## Settings

Choose a free charter number; a deployment's own take 33 to 64.
This example uses 33. Copy stock coding charter 2, keeping its `tools`
514 without the delegate bit (1). Set shell access explicitly so the
recipe works even if your deployment disables it on charter 2; replace
its instructions and name:

```
temper ctl DIR settings show charter 2 --json | jq '{items: [{setting: {kind: "charter", number: 33}, set: (.value | .number = 33 | .name = "tester" | .shell = true | .instructions = "Run and write the tests you are asked for. Report each test, its path, its content and its result. Fix nothing.\n")}]}' > FILE
```

Apply FILE as in temper help configure, step 3. Widen the starter's
charter authority within the ceilings as *Authority for new charters*
says; a way grants no authority. Copy the charter into the project's
`.temper/charters/tester.md` with `charter copy tester` and add a way
at `.temper/ways/tester.toml`:

```toml
headline = "Test and report"
start = "test"
[tasks.test]
executor = { agent = "tester" }
contract = "report"
```

Add `tester` to `offer` in `.temper/ways.toml` and land those files.
Start it with the tests to run in TEXT (temper help ctl-work):

```
temper ctl DIR work start --project PROJECT --way tester --as-allowed TEXT --key KEY
```

## Enforced and followed

- **Enforced:** without the delegate family, the charter offers no `change`,
  `goal` or `delegate`. The report recipe holds no branch, so its runs
  have no `deliver`, `write`, `edit` or `remove`; tests are written through the shell.
- **Enforced:** `effect_forge` can write an issue, a comment or a status, not
  a landing. It and `propose` remain offered; calls need the task's authority.
  What the tester proposes waits for a party who may decide it
  (temper help proposal).
- **Followed:** the instructions to test, report each test's path and content,
  and fix nothing; whoever reads its result starts another task's change.
- **Not:** a report contract does not choose confinement. An unconfined
  attempt's shell commands have the worker account's access. For projects
  on the live `run-confinement` list, new assignments require the worker's
  stock fence. A report contract alone does not
  stop a push.

## Checking it took

```
temper ctl DIR settings show charter 33
```

The first line is `charter 33, revision REVISION`; the whole value follows.
Check `tools` is 514, with 514 & 1 = 0.

```
temper ctl DIR task show TASK --json
```

Check `result_contract` is `{"report":{"words":16000}}`, `resources` is empty
(no goal branch), and read the task's `authority`.

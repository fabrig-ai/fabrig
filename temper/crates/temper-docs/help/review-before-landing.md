# Review before landing

Kind: recipe

Require a person's approval on the forge before a project's changes land.

## Goal

Each covered change in PROJECT needs approval on the forge from a person
holding role ROLE, in addition to the rule's gates and any reviews its way names.

## Settings

Edit the applicable `[[rules]]` entry in PROJECT’s home repository’s
`.temper/landing.toml`. If the project has no rules yet, write one with
the stock coverage, CI and up-to-date requirements, as below. Keep any
gates in an existing rule. See temper help landing-rule for rule
patterns and when to choose `clean` freshness.

The person must first be known on the forge in that project role: follow
*Human approvals* in temper help configure. A refusal names the project,
role, forge, required count and eligible count. A rule covering the
playground's forge is refused.

Add the approval below to the applicable rule, with ROLE’s number in
place of `1`. For a project starting from stock rule 1, the new rule is:

```toml
[[rules]]
pattern = { segments = ["branch"], last = "open", value = "" }
enforce = true
ci = true
up_to_date = true
approvals = [{ role = 1, people = 1, freshness = "exact" }]
```

Submit the file change for landing as a project owner.

## Enforced and followed

- **Enforced:** temper merges no change covered by the rule until the
  approval counts. The change waits for the approval as well as required
  CI and any blocking gates.
- **Followed:** the person reviews the pull request on the forge and
  approves its head.
- **Not:** a push made on the forge outside temper is not stopped by this rule.

## Checking it took

Check the `approvals` entry in the landed `.temper/landing.toml`, or ask
Temper to `see settings landing-rule 1 project PROJECT`.

On a change past its CI and gate, awaiting that approval:

```
temper ctl DIR change show TASK
```

These lines name PROJECT, ROLE and the pull request's address URL:

```
approval: scope PROJECT rule 1 role ROLE exact required 1; reviews complete; counted 0; remaining 1
next: review the pull request URL for the required role; only a mapped project person counts
```

# Review before landing

Kind: recipe

Require a person's approval on the forge before a project's changes land, keeping the agent review.

## Goal

Each change into PROJECT's branches lands only after a person holding role
ROLE approves it on the forge, with the agent review kept.

## Settings

Edit the applicable `[[rules]]` entry in PROJECT’s home repository’s
`.temper/landing.toml`. If you are starting from the stock rule, keep its
coverage and all other members. See temper help landing-rule for rule
patterns and when to choose `clean` freshness.

The person must first be known on the forge in that project role: follow
*Human approvals* in temper help configure. A refusal names the project,
role, forge, required count and eligible count. A rule covering the
playground's forge is refused.

Add one approval requiring one person, with ROLE’s number in place of `1`:

```toml
approvals = [{ role = 1, people = 1, freshness = "exact" }]
```

Submit the file change for landing as a project owner.

## Enforced and followed

- **Enforced:** temper merges no change covered by the rule until the
  approval counts. After CI and its gate pass, the change waits at the
  queue's front, keeping its turn, with `step: first`.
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

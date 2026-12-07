# `.temper/landing.toml`, a project's landing

Provisional, 2026-12-07, from `../draft/project-as-code.md`, 4.1 and 4.3,
step 1 (its section 10, part 2). What a project's `.temper/landing.toml`
says: its landing rules, kind 2's, and how it lands, kind 4's members,
the owners' sign-off among them. Its form is read here, and the checks
it adds to the judgement of `.temper/` (`temper-dir.md`, 8) are section
5's. How the forge lands a project by it in place of kinds 2 and 4, and
refuses either kind while it holds, is `../domain/landing-settings.md`,
1.5.

## 1. In one page

- **What it holds** (2 to 4): `[[rules]]`, the project's landing rules,
  kind 2's `LandingRule` member for member but `sets`; `[landing]`, kind
  4's members by their names, `temper_dir_sign_off` as `sign_off`, but
  `combine` and the two caps. Left out, each is the stock's: its rule 1,
  and each member at its default.
- **A method file of the home** (`temper-dir.md`, 2 and 6): read from
  the project's home repository alone, kept in the home's revision with
  `ways.toml`, `ways/`, `charters/` and `areas.toml`, and refused in any
  other repository.
- **Present, it is the project's landing:** a home whose last good
  revision holds it lands the project by the file, kinds 2 and 4 unread
  but for the members the file doesn't hold
  (`../domain/landing-settings.md`, 1.5).
- **The checks** (5): its form and format, then kind 2's and kind 4's
  checks with the deployment's figures; each fault `FILE:LINE: why`.
- **Written out** (6): kinds 2 and 4 as stored write out as a file that
  reads back to them, for `temper ctl settings show project-landing
  --as-file` and Ask temper's `see settings landing`.
- **Format 1** (7); no stored value or setting moves (8).

## 2. The file

TOML, read by `skein-toml` (`skein/docs/design/data/toml.md`), at most
65,536 bytes, at `.temper/landing.toml` alone, a regular file
(`temper-dir.md`, 2). Its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | a whole number from 1 (`temper-dir.md`, 7) | 1 |
| `rules` | an array of tables, each a rule (3), at least one, in the rules' order | the stock's rule 1 alone |
| `landing` | a table: how the project lands (4) | each member at its default |

- **The stock, written out:** `../draft/project-as-code.md`, 4.1's text
  reads to the stock's rule 1 (`configuration/stock-settings.md`, 1)
  and each member at its default, as an empty file does.
- **No rule is no file's:** `rules = []` is a fault,
  ``.temper/landing.toml:3: `rules`: at least one rule; leave it out
  for the stock's rule 1``, since a project holds the stock's rule 1
  wherever it sets none (`../domain/forge/change/gates.md`, 3).
- **An unknown key is a fault,** at any depth, naming its line, as in
  `ways.toml` (`temper-dir.md`, 3.1): ``.temper/landing.toml:9: unknown
  key `retries` ``. A key a later design adds reads from the build that
  adds it, and an older build refuses it
  (`configuration/file-formats.md`, 4).
- **A value of another type** is a fault naming its key and what it must
  be: ``.temper/landing.toml:5: `enforce`: true or false``.
- **A key a rule needs and lacks** is a fault at its table's header
  line: ``.temper/landing.toml:4: `[[rules]]` has no `pattern` ``.

## 3. A rule

Kind 2's `LandingRule` (`configuration/settings-kinds.md`, 1;
`../domain/forge/change/gates.md`, 2), its `sets` left out:

| Key | Its value | Absent |
|---|---|---|
| `pattern` | an inline table: `segments`, an array of texts, kind 2's pattern's segments, beginning at `"branch"` or at `"forge"` as kind 2's may (`configuration/settings-kinds.md`, 1, *A project's rule may name a branch*); `last`, `"exact"` or `"open"`; and `value`, a text, the branch's name past the segments, whole under `exact` and its beginning under `open` | a fault |
| `enforce` | true or false | a fault |
| `ci` | true or false | a fault |
| `up_to_date` | true or false | a fault |
| `gates` | an array of inline tables, each `number`, a whole number, the gate's; `blocking`, true or false; and `freshness`, `"exact"` or `"clean"` | none |
| `approvals` | an array of inline tables, each `role`, a whole number, the role's; `people`, a whole number; and `freshness`, as a gate's | none |

- **A rule's number** is its place in the file, from 1.
- **Texts are UTF-8:** a segment's and a value's bytes are the text's.
- **`sets` is a fault,** in kind 2's words: ``.temper/landing.toml:9:
  `sets`: a landing rule names no path set: rules by path are written
  in .temper/ways.toml``.

## 4. How it lands

`[landing]`: the members of kind 4's record (`../domain/landing-settings.md`,
1.1), by the names `settings apply` takes (1.1 there, *Named*), each
left out at its default:

| Key | Its value | Absent |
|---|---|---|
| `by` | `"queue"` or `"turn"` | `"queue"` |
| `batch` | a whole number from 1 to the deployment's `forge.landing_members` | 1 |
| `landing_attempts` | a whole number from 1 to 255 | 3 |
| `sign_off` | true or false: kind 4's `temper_dir_sign_off` (`../domain/forge/temper-dir.md`, 5) | true |
| `flakes` | `"none"`, or an inline table `{ rerun = N }`, N from 0 to the deployment's `checkout.rerun_processes` | `rerun` at that figure |
| `gate_retries` | a whole number from 0 to 255 | 2 |
| `gate_timeout_ms` | a whole number from 60,000 to 86,400,000 | 3,600,000 |
| `tier_retries` | a whole number from 0 to 255 | 2 |
| `verification_bound_ms` | a whole number of milliseconds, as kind 4 holds it | 7,200,000 |
| `wait` | `"cleared"` or `"landed"` | `"cleared"` |
| `repairs` | an inline table: `repair_goals`, `repair_attempts` and `repair_deadline_ms`, each within kind 4's bounds; with `wait = "landed"` alone | none |
| `copy_idle_ask_seconds` | a whole number from 3,600 to 31,536,000 | 259,200 |

- **Not the file's,** each a fault at its line:
  - `combine`, `ways.toml`'s (`way-file.md`, 6):
    ``.temper/landing.toml:12: `combine` is .temper/ways.toml's, in its
    [defaults]``;
  - `hook_timeout_max_seconds` and `live_copies_per_person`, the
    deployment's (`../draft/project-as-code.md`, 4.1):
    ``.temper/landing.toml:13: `hook_timeout_max_seconds` is the
    deployment's limit forge.hook_timeout_max_ms``, and the same naming
    `forge.live_copies_per_person`;
  - `temper_dir_sign_off`: ``.temper/landing.toml:14:
    `temper_dir_sign_off` is `sign_off` here``.
- **A member kind 4's record lacks** (`prepare`, `key`, `pins`,
  `dependencies_join`, `suspects`, `red_pauses`, `findings`,
  `questions_on_forge`) is an unknown key; the build that adds one to
  the record reads it here too.

## 5. What the judgement adds

The file's checks join the judgement of `.temper/` (`temper-dir.md`, 8)
wherever the tree holds `landing.toml`, at its place in the judgement's
order, each fault `FILE:LINE: why`:

1. **Its form and format** (2 to 4; `temper-dir.md`, 7). A format the
   build doesn't read, or a form that doesn't read, judges nothing
   further.
2. **Kind 2's and kind 4's checks with the deployment's figures,** as a
   value of either kind is judged when proposed
   (`configuration/settings-kinds.md`, 1; `../domain/landing-settings.md`,
   1.1), in the file's order: at most `forge.landing_rules` rules; each
   rule's pattern within jig's pattern bounds, at most
   `forge.change_policy.gates` gates, none twice, and its approvals each
   a role under `authority.roles`, none twice, of one person or more;
   `batch` within `forge.landing_members`; `flakes`' N within
   `checkout.rerun_processes`; `repairs` with `wait = "landed"`. A
   fault is at the line of its rule's table or its key, its words the
   field and the rule kind 2's or kind 4's refusal names, with the
   figure: ``.temper/landing.toml:14: `batch`: 8 is past this
   deployment's forge.landing_members, 4``. Never cut to the figure.

Not judged here: `turn`'s refusals that read the deployment's jobs or a
repository's forge (`../domain/landing-settings.md`, 1.1), which the
start judges as it judges a stored kind 4 (1.5 there). Nor is whether an approval's role has people known on the
forge a rule covers (`../domain/forge/change/gates.md`, 3), which no
tree shows (11).

## 6. One reader, and written out

- **One reader** in `temper-protocol-temper-dir` reads the text to the
  file's rules, in order, each with its line, and its landing, a kind 4
  value whose `combine` and two caps are their defaults, the file never
  holding them, for every caller: the judgement, the forge's start and
  its taking of a revision (`../domain/landing-settings.md`, 1.5), and
  the write-out's tests.
- **Written out:** kind 2's rules and a kind 4 value write out as a file
  with no `format`: a `[[rules]]` table per rule in its number's order,
  each key of section 3 in the table's order, `pattern` an inline table
  and `gates` and `approvals` arrays of inline tables, each left out
  where empty; then `[landing]`, with `by` and `sign_off` always and
  every other member of section 4 off its default, in the table's order,
  `flakes` and `repairs` inline. A member the file doesn't hold, off its
  default, follows as a comment saying where it lives:
  `# combine: main MAIN, other OTHER; it is .temper/ways.toml's, in its
  [defaults]`, `# hook_timeout_max_seconds: N; it is the deployment's
  limit forge.hook_timeout_max_ms`, and the same for
  `live_copies_per_person`. A rule's `sets`, which no rule the forge
  admits holds, is left out.
- **It reads back:** what is written reads to the same rules in the same
  order and the same members, `combine` and the two caps at their
  defaults. The stock written out is 4.1's text of
  `../draft/project-as-code.md` without its comments and `format`.
- **What can't be written is refused,** naming why: a pattern's segment
  or value that isn't UTF-8, ``rule 3's pattern isn't UTF-8 text, which
  .temper/landing.toml can't hold``; a text past the file's 65,536
  bytes, ``past what .temper/landing.toml holds, 65,536 bytes``.

## 7. Formats

- **Format 1** is the form of sections 2 to 4, the newest; the rule is
  `configuration/file-formats.md`'s, whole (`temper-dir.md`, 7).
- **Frozen fixture:** `temper/crates/temper-protocol-temper-dir/formats/landing/1/`
  holds a `.temper/landing.toml`, 4.1's text of
  `../draft/project-as-code.md` whole, its comments and `format = 1`
  included. Its reader's test reads it to the stock's rule 1 and each
  member at its default, pinned.

## 8. Upgrades

- **A new file:** a build before this design neither reads nor judges
  `landing.toml` (`temper-dir.md`, 2: the rest of `.temper/` is not
  judged), so a file landed before the redeploy that carries this
  design changes nothing until that build reads the home at its start.
- **No setting moves:** kinds 2 and 4 keep every member, and a project
  whose home holds no file lands by them as before. They retire later,
  once dev.fabrig.ai has landed its file
  (`../draft/project-as-code.md`, 4.3, steps 2 and 3).

## 9. Testing

Focused, in the reader's crate, with fuzzy where it says; the forge's
part is `../domain/landing-settings.md`, 1.5's.

- **Every form fault** of sections 2 to 4: a table of texts, each with
  its words and line.
- **Every member at its bound** reads, and one past each of its own
  bounds is a fault; each figure's check of 5, 2 with given figures, at
  the figure and one past it.
- **The fixture** of 7 reads to its pinned values, and the stock written
  out is its text without comments and `format`.
- **Written out and read back:** fixed cases, the comments for
  `combine` and the caps among them, and fuzzy: any rules and kind 4
  value within the bounds write out to a text that reads back to them.

## 10. Later

- **One kind of rule:** `[[rules]]`, by branch, and `ways.toml`'s
  `[[defaults.rules]]`, by path, folded into one
  (`../draft/project-as-code.md`, 11).
- **Kind 4's other members** join `[landing]` as each joins kind 4's
  record (4).

## 11. Open questions

- **A rule no one can meet:** a file's rule whose enforcing approvals no
  person known on a covered forge can give holds every merge it covers,
  the file's own fix among them, until the file changes from outside
  temper, where kind 2's root check would have refused it
  (`configuration/settings-kinds.md`, 1). Default: judged by form and
  figures alone (5), as `ci.toml` is, until the people a role holds on
  each forge reach the judgement.

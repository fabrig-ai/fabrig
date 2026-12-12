# `.temper/roles/NAME.toml`, a project's standing role

Provisional, 2026-12-07, from `../draft/roles-as-code.md`, sections 2 and
9. What a file of a project's `.temper/roles/` says: one standing role,
its charter, its brief, its budget each period, its cadence, the topics
it hears and its grant. Its form is read here, and the checks it adds to
the judgement of `.temper/` (`temper-dir.md`, 8) are section 4's. How
the forge starts, amends and ends the role a file names is
`../domain/forge/temper-dir.md`, 3, and what a standing role is and
does, `../domain/agent/standing.md`.

## 1. In one page

- **One file, one role** (2): `.temper/roles/NAME.toml`, NAME the role's
  name and its title wherever a read names it.
- **A method file of the home** (`temper-dir.md`, 2 and 6): read from
  the project's home repository alone, kept in the home's revision with
  the other method files, and refused in any other repository. A tree
  holding `roles/` alone holds method.
- **Its words are the project's** (3): `charter` names a file of the
  same tree's `.temper/charters/`, never the deployment's charter alone.
- **Its keys write what `role start` wrote** (5): the reader lays the
  file down as template 7's fill, the spec's words being `brief`, then
  the grant's lines, then the `Hears:` lines.
- **Bounded by the deployment** (4): `budget` at most kind 22's
  `forge.role_budget`.
- **Format 1** (6); no stored layout moves for the file (7).

## 2. The file

TOML, read by `skein-toml` (`skein/docs/design/data/toml.md`), at most
65,536 bytes, a regular file directly in `.temper/roles/`
(`temper-dir.md`, 2). Its stem is a name (`temper-dir.md`, 4). Its keys
at format 1, all at its top table:

| Key | Its value | Absent |
|---|---|---|
| `format` | a whole number from 1 (`temper-dir.md`, 7) | 1 |
| `charter` | a name: the project's charter of that name, `.temper/charters/NAME.md` in the same tree (3) | a fault |
| `brief` | text, 1 to 65,536 bytes of UTF-8: the role's spec words, what it covers and how; no line of it a grant's or a topic's (4) | a fault |
| `budget` | a string holding an amount as `temper ctl` reads one (`../client/ctl/results.md`, 1), `"25"` or `"12.50"`: its budget each period, above 0 | a fault |
| `cadence` | a string `TIME/PERIOD`, as `role start --cadence` read it: TIME a UTC minute, `2026-12-14T06:00Z`, and PERIOD a whole number then `h` or `d`, from 1 hour to 366 days (jig's `domain/tasks/cadence.md`, 2) | template 7's (`configuration/stock-settings.md`, 1) |
| `hears` | an array of at most 4 strings, each a topic as a `Hears:` line names one after `Hears: ` (`../domain/forge/topics.md`, 1.4), none twice | none |
| `ways` | an array of 1 to 16 names, none twice: the ways the role may start, its grant's `Ways:` (`way-reader.md`, 1.2) | no grant: the project's default way alone (`../domain/ways/README.md`, 10) |
| `may_set` | an array of the values `May set:` takes (`way-reader.md`, 1.2) | none |
| `may_tighten` | an array of the values `May tighten:` takes | none |

```toml
# .temper/roles/triager.toml
format = 1
charter = "triager"
budget = "25"
cadence = "2026-12-14T06:00Z/7d"
hears = ["landings acme/shop main"]
ways = ["change"]
brief = """
Own the findings that no area claims. Each Monday, report what came
in and whom you handed it to.
"""
```

- **An unknown key is a fault,** at its line, as in `ways.toml`
  (`temper-dir.md`, 3.1): ``.temper/roles/triager.toml:6: unknown key
  `person`: a role's person is the project's owner with the lowest
  number``, the words after the key's for `person` alone. A key a later
  design adds reads from the build that adds it, and an older build
  refuses it (`configuration/file-formats.md`, 4).
- **A value of another type or out of its bounds** is a fault naming its
  key and what it must be, at its line: ``.temper/roles/triager.toml:4:
  `budget`: an amount with at most two decimals, as "130" or "1.25"``.
- **A key the file needs and lacks** is a fault at line 1:
  ``.temper/roles/triager.toml:1: no `charter`: name a charter of
  .temper/charters/``.

## 3. Its charter

- **The project's:** `charter` names a file of the same tree's
  `.temper/charters/`, as a way's agents' charters do
  (`../domain/agent/project-charters.md`, 3): ``.temper/roles/triager.toml:2:
  `charter`: `triager` has no file: .temper/charters/triager.md``.
- **Run by a deployment's charter:** the charter's file is read as any
  (`temper-dir.md`, 3.3), and its settings charter is its front matter's
  `settings`, or, where it names none, the deployment's charter of its
  own name. A role's charter names `settings = "standing-role"`, charter
  13 (`configuration/stock-settings.md`, 1). Where it names none and the
  deployment's charters (`temper-dir.md`, 8.1) hold none of its name,
  the role's line is a fault beside the charter file's own:
  ``.temper/roles/triager.toml:2: `charter`: .temper/charters/triager.md
  names no settings, and the deployment has no charter triager: write
  settings = "standing-role"``. A `settings` the deployment doesn't
  offer is the charter file's fault alone (`temper-dir.md`, 8).

## 4. What the judgement adds

The file's checks join the judgement of `.temper/` (`temper-dir.md`, 8)
for each file in `roles/`, at its place in the judgement's order (paths
in byte order, its format first, then its lines), each fault
`FILE:LINE: why`:

1. **Its form and format** (2; `temper-dir.md`, 7). A format the build
   doesn't read, or a form that doesn't read, judges nothing further.
2. **Its values,** each at its line: `cadence`'s time and period;
   `hears`, each a topic's form as `Hears:` reads one, at most 4;
   `ways`, `may_set` and `may_tighten` as `way-reader.md`, 1.2 judges the
   grant's lines, its words, ``.temper/roles/triager.toml:7:
   `may_tighten` names `llm`, which only `may_set` gives``, and a
   `may_set` or `may_tighten` with no `ways` a fault, ``...: `may_set`
   without `ways`: a role sets values only in the ways it may start``.
3. **Its brief holds no grant:** a line of `brief` that a grant's or a
   topic's reader would read (`Ways:`, `May set:`, `May tighten:`,
   `Hears:`, from its first byte) is a fault at the brief's line,
   ``.temper/roles/triager.toml:9: `brief`: its line 3 is a grant's
   `Ways:`; name the ways in `ways` ``.
4. **Its charter** (3): its file, then its settings charter.
5. **Its ways,** each one the tree offers: `ways.toml`'s `offer` where
   the tree holds it, else the stock's ways
   (`../domain/forge/temper-dir-stock.md`, 3): ``.temper/roles/triager.toml:7:
   `ways` names `porting`, which the project doesn't offer``.
6. **Its budget** within the deployment's figure, the file's amount and
   the figure each printed as an amount, its decimals only where not
   zero: ``.temper/roles/triager.toml:4: `budget`: 250 is past this
   deployment's forge.role_budget, 100``
   (`configuration/limit-settings.md`, 2.3).

Beside the files, judged as `ways/` and `charters/` are
(`temper-dir.md`, 2 and 6):

- **`roles/` is temper's:** an entry there that isn't a regular file
  named `.temper/roles/NAME.toml` is a fault, a directory, a link or a
  submodule among them, ``.temper/roles/notes.md: temper reads a
  NAME.toml regular file here``.
- **Its home:** in a repository that isn't the project's home,
  `roles/` is a fault whatever it holds, ``.temper/roles: a project's
  roles live in its home repository, OWNER/NAME``, or ``...: a
  project's roles live in its home repository, and it has none``,
  judged last, as every home fault is.

## 5. One reader

- **One reader** in `temper-protocol-temper-dir` reads a file's text to
  its role, for every caller: the judgement, the forge's roles
  (`../domain/forge/temper-dir.md`, 3) and the clients' reads. Its
  role: the name, the charter's name, the spec's words, the budget in
  spend units, the cadence or none, and each key's line.
- **The spec's words are laid down as `role start` wrote them**
  (`way-reader.md`, 1.2; `../domain/forge/topics.md`, 1.4): `brief`, its
  trailing line feeds dropped; where the file names a grant or a topic,
  a blank line, then `Ways:`, `May set:` and `May tighten:` where each
  names any, in that order, names in the file's order, joined by a
  comma and a space, then one `Hears: TOPIC` line for each of `hears`,
  in order, each line ending in a line feed. The grant's and the
  topics' readers read them back to the file's ways, values and topics.
- **The amount and the cadence** are read by the parsers `temper ctl`'s
  argv reads them with, moved to the protocol layer so that the file and
  ctl read the same text alike.

## 6. Formats

- **Format 1** is the form of sections 2 and 3, the newest; the rule is
  `configuration/file-formats.md`'s, whole (`temper-dir.md`, 7).
- **Frozen fixture:** `temper/crates/temper-protocol-temper-dir/formats/roles/1/`
  holds a `.temper/` at format 1 naming no `format`: `.temper/roles/triager.toml`
  with every key, its brief two lines of which one holds a quote and a
  non-ASCII letter, and `.temper/charters/triager.md` naming `settings =
  "standing-role"`. Its reader's test reads it to the role it holds,
  pinned: its charter, its spec's words byte for byte, its budget, its
  cadence.

## 7. Upgrades

- **A new file:** a build before this design neither reads nor judges
  `roles/` (`temper-dir.md`, 2, *The rest of `.temper/` is not judged*),
  so a file landed before the redeploy that carries it changes nothing
  until a start of that build.
- **The home's revision** keeps the file among its method's files, as
  bytes beside the others' (`../domain/forge/temper-dir.md`, 3): no
  stored layout moves for the file. The forge's record of which task is
  each role's is `../domain/forge/temper-dir.md`, 3's.

## 8. Testing

Focused, in the reader's crate, with fuzzy where it says.

- **Every fault** of sections 2 to 4: a table of texts, each with its
  words and line; a missing `charter`, a charter with no file, and one
  with no settings and no deployment's charter of its name; a budget
  past `forge.role_budget`, with both figures; `roles/` in a tree
  judged as another repository's; an entry of `roles/` that isn't a
  `NAME.toml` regular file.
- **The fixture** of 6 reads to its pinned role.
- **A method file:** a tree holding `roles/` alone holds method
  (`temper-dir.md`, 2), and its files' bytes are among the files the
  judgement gives the home's revision.
- **Laid down and read back:** fixed cases, and fuzzy: any role within
  the bounds of 2 lays down spec words whose grant and `Hears:` lines
  read back to its `ways`, `may_set`, `may_tighten` and `hears`.

## 9. Later

- **Areas' owners and the triager** name a role by its file's name in
  `areas.toml` (`../draft/roles-as-code.md`, 10).

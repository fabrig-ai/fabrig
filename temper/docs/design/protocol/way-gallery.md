# The gallery of ways

Provisional, 2026-11-29, from `../draft/ways-recipes.md`, section 5, and
`../draft/ways-gallery.md` (`../draft/ways.execution.md`, W9, W12 and W13). The ways
and defaults temper ships as references: what each entry is, which this
build holds and which wait for what they need, how a project takes one,
how Ask temper knows them and every part a way is made of, and how each
is tested. A way's file is `way-file.md`; how a way runs is
`../domain/ways/README.md`; the path a way's work takes is
`../domain/forge/change/branch-path.md`, 2.1.

## 1. In one page

- **Entries built into temper,** each its files whole, as a project
  would hold them, and each a fixture of its tests (5).
- **Four kinds** (2): a way; a default of `ways.toml`; the floor's
  settings; a standing role's grant.
- **No offer:** none runs anywhere until a project takes it. A project
  without `ways.toml` is offered the stock ways alone, `land`, `change`,
  `goal` and `milestone` (`../domain/ways/README.md`, 2), the gallery's
  first entries, so a project that takes nothing runs as before.
- **Built or held:** an entry whose needs this build doesn't read is
  held, named with what it needs, and holds no file.
- **Taken** by `temper ctl way copy` for a way (`../client/ctl/ways.md`,
  3) or by adding it to a batch on How work runs
  (`../client/pages/settings-workflow.md`, 1). A default is written into
  `ways.toml` by hand, with any `landing.toml` it holds landed beside
  it, and the floor's settings are proposed to the project's owners
  (`../draft/ways-temper-dir.md`, 2), by hand or by Ask temper.
- **Known to the agents** (3) by two reference pages: `way-gallery`, the
  entries, and `way-file`, every part of a way: a chat in its own copy
  writes a way from them, and Ask temper explains one and sends a
  person to such a chat.

## 2. The entries

In this order, the stock four first:

| Entry | Kind | What it shows | Here |
|---|---|---|---|
| `land` | a way, a chat's landing exit | what you and your chat made lands by code when you accept it, after CI, with no review since you were there | the stock's file (`way-file.md`, 8) |
| `change` | a way | you describe it, an agent builds it, review and CI land it | the stock's file (`way-file.md`, 8) |
| `goal` | a way | one goal built on its own branch, its changes delegated into it, landing whole when it's done | the stock's file |
| `milestone` | a way | design first, each goal built on its own branch, landing when it's done | the stock's file |
| `owner-approved-milestone` | a way | as Milestone, each goal's branch landing on an owner's approval; one milestone stricter, set at its start | built |
| `docs-fast-lane` | a default | a change touching only documentation skips CI; any other waits for it | built |
| `sensitive-paths` | a default | a change touching named paths waits for two owners, whatever the way | built |
| `second-opinion` | a way | the stock review and a second, by a lens and a charter of its own | built |
| `hotfix` | a way | straight into main, first in line, decided now and told after, CI still required | built |
| `night-batch` | a way | many small goals on a cheaper model, at low priority, landing in turns of four | built |
| `careful-newcomer` | a way | every decision waits for its requester, whatever the dial | built |
| `standing-triage` | a grant | a standing triager starts `change`, and milestones only through its person | built |
| `one-landing-milestone` | a way | a milestone on a branch of its own, caught up after each landing, landing whole on an owner's approval | built |

- **Its files** are `../draft/ways-gallery.md`'s, as this build reads
  them:
  - `docs-fast-lane`: `.temper/ways.toml` offering `change` and
    `milestone`, its default the first, its rule written `sets = ["docs"]` with `unless_only =
    true` (`way-file.md`, 6); the two ways' files with `ci` left out of
    their landings into `base`, so they take the default's `false`, and
    with no `max_verdicts` on Change's review, as the draft's file has
    none: it stays uncapped and shares the floor's rule 1 as an uncapped
    review does, where a capped one would be a second review beside
    that explicit rule (`../domain/forge/change/review-rounds.md`, 1
    and 2); and the floor's part, `.temper/landing.toml` holding one rule, the
    stock's rule 1 but without CI (`landing-file.md`, 3), since a
    project's stored rule is retired (`configuration/settings-kinds.md`,
    1) and the forge refuses one.
  - `sensitive-paths`: `.temper/ways.toml`'s `[[defaults.sets]]` `auth`,
    its `reaches` `"must-ask"`, and a `[[defaults.rules]]` naming it and
    asking two owners of a change touching it (`way-file.md`, 6), so
    that changing it is a change to `.temper/` an owner signs off
    (`../domain/forge/temper-dir.md`, 5); no setting holds a path set
    (`configuration/settings-kinds.md`, 1).
  - `second-opinion`: its way's file and its own charter,
    `.temper/charters/data-safety-reviewer.md`, whole.
  - `standing-triage`: the grant's lines, `Ways: change,
    milestone` (`way-file.md`, 7.2): a way starting with a gathering is
    proposed to the role's person whatever the grant
    (`../domain/ways/README.md`, 10), so the grant names Milestone
    among its ways, and no value it may set.
  - `hotfix` and `night-batch`: their way's files whole, as the draft
    writes them. `night-batch` shares landings only in a project landing
    by turn, four at a time where its `batch` is at least four
    (`../domain/landing-share.md`, 5); elsewhere its goals land as
    Milestone's do.
  - `one-landing-milestone`: its way's file whole, as the draft writes
    it: a gathering holding a branch, caught up after each landing and
    landing into `base` on one owner's approval with CI; its goals
    landing into it with the stock review and CI (`way-file.md`, 4.2;
    `../domain/milestones.md`, 12).
- **A file's path:** a project's file by its path from the repository's
  root, `.temper/ways/NAME.toml` or `.temper/landing.toml`; no entry
  holds a settings file; a grant's lines `grant`. A way's entry holds its own file first.
- **The stock's charters aren't its files:** a way names `implementer`,
  `reviewer` and `goal` by name, and whoever takes it writes them from
  the deployment's words, as `way copy` does; an entry's own charter is
  one of its files.
- **Models** an entry names are judged by their form (`way-file.md`,
  3.1): a deployment lacking one runs the entry by its charter's
  choice.
- **The stock ways'** files, `land`'s, `change`'s, `goal`'s and
  `milestone`'s, are the stock's,
  one text each, never a copy; `land`'s takes the place Pair's held
  entry had (`../draft/one-door.md`, 11).
- **A held entry joins** the built ones, its files with it, with the
  goal that lands what it needs, as one-landing-milestone joined with
  W13 and hotfix and night-batch with W12.
- **Names** are `temper-dir.md`, 4's, unique among the entries.
- **Drawn for a project:** every entry rides on the project's `ways`
  watch, in this order, a row of its kind
  (`../client/forge/records.md`, 13, `GalleryRow`), so that How work
  runs and a new project's step show the gallery as the engine derives
  it. A built way is drawn as a way the project offers is
  (`../domain/forge/change/branch-path.md`, 2.1, *A way offered*), from
  its own files laid over the home's last good tree, the project's
  floor and charters as they stand, each charter of the entry's own
  marked `NAME, the gallery's` on its card. A default, the floor's
  settings and a grant are listed with their name, line and the paths
  of the files they set, and not drawn; a held entry with what it
  needs. The entries are compiled data, so the rows change only with
  the project's floor, charters and tree.

## 3. Known to the agents

- **The page `way-gallery`,** a reference page (`documentation.md`, 8)
  rendered from the gallery's table: an entry a section, in 2's order,
  saying its kind and what it shows; for a held entry, what it needs and
  that this build doesn't hold it; for a built one, each file whole
  under its path, then how it is taken: a way by `temper ctl way copy
  NAME`; a default's files, `landing.toml` among them, landed in the
  project's home; settings proposed with `temper ctl settings propose FILE
  --against REVISION`, the project's number in place of 1; a grant by
  `temper ctl role start`'s `--way`, one a way.
- **The page `way-file`,** rendered from the reader's names
  (`way-file.md`, 7.3): every part of a way's file, of `ways.toml` and of
  a role's grant, a section a place and a row a name, saying what it
  does, its values and bound, what leaving it out means, and who else
  sets its value, by the four layers (`../domain/ways/README.md`, 3), so
  that a chat can write any way that is possible, an entry of the
  gallery or not.
- **Read** with `see help` by Ask temper and with `read_docs` by every
  other run (`documentation.md`, 5). The stock chat charter names both
  pages for a chat that adds or changes a way, which it writes in its
  copy and lands by its landing exit (`../domain/copies/README.md`, 4).
  Ask temper's instructions name both pages and send a person who wants
  a way to such a chat, from How work runs' "Describe a way" or a way's
  "Change" (`../domain/agent/ask-temper.md`): no act of Ask temper's
  writes a repository's `.temper/`.

## 4. Upgrades

- **Compiled data and documentation:** no stored value, worker or
  configuration changes. A project's files are what it landed, so a
  later build's gallery reaches no project by itself. The `ways` watch's
  rows of it are wire fields with defaults, under the client wire's
  fingerprint (`../client/forge/records.md`, 13).
- **`hand-it-over` is `change`** from the build of
  `../draft/ways-only.md`, 3.2: `way copy hand-it-over` is refused as a
  name the gallery lacks, and a project that copied it keeps its file
  and its name.
- **dev.fabrig.ai** needs no step.

## 5. Testing

Focused, with fuzzy where it says.

- **The table:** each built entry's files read with no fault and its tree
  judged with no fault (`temper-dir.md`, 8), the stock's charters by
  name given the stock's words; a `landing.toml` reads with no fault
  (`landing-file.md`, 2); the floor's settings decode as `settings
  apply` reads them; a grant reads (`way-file.md`, 7.2); the stock
  four's entries are the stock's texts; a held entry holds no
  file and names what it needs; names unique and of their form.
- **The pages:** each equal to its rendering and within the reference
  bound; every name the reader takes a row of `way-file`'s table
  (`way-file.md`, 10).
- **`way copy`:** `../client/ctl/ways.md`, 5.
- **Stories,** in the engine's domain world over the fake forge: each
  built entry landed in a project's home and read good, work run through
  it to landing, and the stops its changes took checked against its
  work's path (`../domain/forge/change/branch-path.md`, 2.1): each stop
  the path draws taken, in order; one made only when needed, or one that
  rules by path alone ask, only where the run made it; and nothing taken
  that it doesn't draw.
  - `change`: a change reviewed and checked, then merged.
  - `goal`: a change into the goal's branch, then the branch landing
    whole.
  - `second-opinion`: two reviews: the floor's, which judges the way's
    `review` too, its `reviewer` the deployment's word for word
    (`../domain/ways/README.md`, 7), and `safety` by its charter, its
    lens in its review's words.
  - `careful-newcomer`: a producer's decision of a kind the stock's
    `change` decides reaching its requester, hands-off, judged for them by the way's
    `[reaches]` (`../domain/forge/attention.md`, 5); the stock's in a
    project without `ways.toml` asked as before.
  - `milestone`: a goal's change into its branch, then the branch
    landing whole.
  - `owner-approved-milestone`: the branch waiting for an owner; a
    milestone started with `--approval owner:2` waiting for two.
  - `docs-fast-lane`: a change touching only documentation landing with
    no CI, one touching a source file waiting for it.
  - `sensitive-paths`: a change touching `auth/` waiting for two owners,
    one that doesn't landing without.
  - `standing-triage`: a role with the grant starting `change`, its
    default, its stops checked, and a call naming `milestone` proposed
    to its person.
  - `hotfix`: its change, ready after a change of a higher priority
    number waiting in the same queue, landing before it, its own
    priority kept; a decision of each kind decided, not asked.
  - `night-batch`: in a project landing by turn with `batch` 4, four of
    its goals' branches landing whole in one landing, each squashed; a
    change of another way waiting among them ending the packing
    (`../domain/landing-share.md`, 3).
  - `one-landing-milestone`: a milestone of two goals, each landing into
    the milestone's branch after its review; a change of another work
    landing into main meanwhile, the milestone's branch caught up after
    it by temper; then whole, its closer landing the branch into main
    once an owner signs, the milestone ending complete with the closer's
    report, its counts its two goals'.
- **Fuzzy,** in the derivation's crate: any way the judgement takes,
  resolved over seeded floors, derives its path within the path's
  bounds, the same twice (`../domain/forge/change/branch-path.md`, 2.1).

## 6. Later

- **The pages** (W14): the gallery at a project's creation, and an entry
  edited before it is written, drawn by `WaysBatch`
  (`../domain/forge/temper-dir.md`, 4.1), its files' texts reaching the
  page by a read still to design. On How work runs an entry joins the
  offered paths after it is added, without editing its files there.
- **The held entries** (2).
- **Copying a default or the floor's settings** into a project by a
  command, beyond writing them by hand or proposing them.

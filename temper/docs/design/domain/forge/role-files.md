# A project's roles, from its files

Provisional, 2026-12-07, from `../../draft/roles-as-code.md`, sections 3
and 8. How the root keeps a project's standing roles
(`../agent/standing.md`) equal to the files of its home's
`.temper/roles/` (`../../protocol/role-file.md`): it starts the role of
each new file, amends the role of each changed one and ends the role of
each file removed, by jig's deployment acts (jig's
`jig/docs/design/domain/people/acts.md`, 3), in the decision that saves a
moved repository revision (`temper-dir.md`, 3). Nothing else moves a
role from a file.

## 1. In one page

- **The record** (2): the revision's `roles`, each role from a file by
  its name, its task and its file as last applied.
- **Taken with the revision** (3): the files in force against the
  record, in the decision that gives jig's core the project's charters.
- **Started, amended, ended** (4, 5, 6): `MakeStanding` from template 7
  for the project's owner with the lowest number; `AmendStanding` to the
  file; `Close`, which moves the role's live work to its person.
- **Its charter's words follow the file** (7): every role from a file
  follows its charter's newest words.
- **Nothing else moves a role** (8): a fault, a failure, the stock, a
  restart and a person's act move none.
- **A refused act is tried again** (9), and the owners are told.
- **Roles already live** (10) are taken over by charter, or left marked.

## 2. The record

- **`roles`, a field of the home's revision** (`temper-dir.md`, 3),
  added with its default, the empty list (`AGENTS.md`, 2): at most 64
  entries, one per role from a file, each:
  - `name`, the role's name, its file's stem (`../../protocol/role-file.md`, 2);
  - `task`, the jig task that is its role;
  - `file`, the SHA-256 of the file's bytes the role was last made or
    amended to.
- **Written** in the decision that takes an act's answer (4 to 6): an
  entry added at a made or a taken-over role, or replaced where the
  role started anew after its task ended (3), its `file` moved at an
  amendment, and removed at a close, the row saved whole, as any save of
  it is. A name is in one entry at most, and a task in one.
- **A role from a file** is a live task an entry holds. Every other live
  standing role of the project (label 3) is not from a file: Team and
  `temper ctl` say so (`../../client/pages/team.md`), and nothing here
  moves it.
- **Erased with the project,** with the row.

## 3. Taken with the revision

- **When:** in the decision that saves a moved `number`, after the root
  gives jig's core the project's charters (`../agent/project-charters.md`,
  4), so that a role binds to the newest set; at a start, once the core
  and the forge have restored, against the revision in force; and at a
  refused act's retry (9). Under the stock (`temper-dir-stock.md`, 2), or
  with no good revision, never.
- **The comparison,** of the revision's `.temper/roles/NAME.toml` files,
  each read by the one reader (`../../protocol/role-file.md`, 5), with
  the record's entries whose task is live, by name:
  - a file with no entry: its role is started (4), or taken over (10);
  - an entry whose file's SHA-256 differs from its `file`: amended (5);
  - an entry whose file is gone: ended (6);
  - an entry whose task is no longer live, ended by anything else: its
    file, if it stands, starts a role anew, whose answer replaces the
    entry; if its file is gone, the entry is dropped in the comparison's
    decision.

  A rename is a removal and an addition: the old name's role ends and
  the new name's starts. All the acts one comparison makes are asked in
  its decision, each its own act, so that one refused leaves the others
  made.
- **Each act keyed,** in the forge connector's key space, by the first
  16 bytes of the SHA-256 of `temper role`, the act's kind, the project,
  the role's name and the revision's `number`, then, for a start and an
  amendment, the file's SHA-256, and, for a take-over and a close, the
  task; a start that replaces an entry whose task ended adds that
  ended task too, so that it is a new act, never answered with the
  ended task: the same act after a restart, against the same revision, has
  the same key, so jig answers it from its saved answer, made once
  (jig's `jig/docs/design/domain/people/acts.md`, 3, *Across a
  restart*). The revision's `number` makes an act at a later landing a
  new one, so that a file removed and landed again whole starts a role
  again, and a file edited back to words it held before is amended
  again, never answered by an earlier act's saved answer. Which acts
  await their answer is kept in memory alone: while one of a role's acts
  awaits, its role is asked nothing more, and once it is answered the
  revision in force is compared again; a start compares again and asks
  again what no entry shows done. A start made whose answer a restart
  lost, while the record holds no entry, is taken over (10) rather than
  answered: either way one task, its entry written.
- **The root's,** in `temper-engine-domain`, beside the project's
  charters (`../agent/project-charters.md`, 4): the forge keeps the row,
  the root asks jig and gives the forge each answer.

## 4. Started

- **By `MakeStanding`,** in the project's scope, for its owner with the
  lowest person number, its requester and funder, its person
  (`../agent/standing.md`, 3); a project with no owner starts none, as a
  refused act (9).
- **Its member,** template 7 as the deployment's settings hold it,
  merged with the project's policy, filled as a client fills a template
  (jig's `jig/docs/design/protocol/configuration-templates.md`, 1), with
  the file's values: its spec's words the file's, as the reader lays
  them down; its budget the file's; its cadence the file's, else the
  template's; its charter the file's `charter`, named by its name (jig's
  `jig/docs/design/domain/engine/project-charters.md`, 4, *Named by its
  name*).
- **Its name** the role's name, given with the member as
  `MakeStanding`'s name (jig's `jig/docs/design/domain/people/acts.md`,
  3), so that the task's title is the role's wherever a read names it;
  its person's to rename from then on, never amended by the root (5),
  and a role taken over (10) keeps the name it has.
- **Answered with its task,** its entry is written (2).

## 5. Amended

- **By `AmendStanding`** of the entry's task: the file's spec's words,
  its budget, its cadence, the file's or else template 7's, counted from
  the amendment's decision, and its charter by name, named each time.
  jig ends the role's open session where its words or its binding
  changed (jig's `jig/docs/design/domain/tasks/standing.md`, 5.2), so
  its next wake starts fresh with them. Its person, its status, its
  history, its talks and its open questions stay.
- **Answered,** its entry's `file` moves to the file's SHA-256.

## 6. Ended

- **By `Close`** of the entry's task, with no grace and the reason
  ``.temper/roles/NAME.toml was removed at C12``, C12 the revision's
  commit's first 12 hexadecimal digits: each live task the role
  requested moves to its person, the goals, changes and follows it
  started among them, their questions reaching that person's Needs you,
  and the role is cancelled (jig's `jig/docs/design/domain/people/acts.md`,
  3). Its status and reports stay readable, as an ended task's are.
- **Answered,** its entry is removed.

## 7. Its charter's words follow the file

- **The set's followers** (`../agent/project-charters.md`, 4) are the
  `charter` names the revision's role files name, none twice, so that
  each role from a file takes the project's newest set at each revision
  taken, its open session ending so that its next wake reads its
  charter's newest words (jig's
  `jig/docs/design/domain/engine/project-charters.md`, 4, *Following*).
  The rule names every role from a file, not the name `triager`.
- **A project's charters are given** where its revision holds
  `ways.toml` or a file of `roles/` (`../agent/project-charters.md`, 3),
  so that a role binds to its project's charter whether or not the
  project names ways.

## 8. Nothing else moves a role

- **A read that fails, or a tree with a fault,** leaves the last good
  revision, and with it its roles, as they were (`temper-dir.md`, 3).
- **A project that runs the stock** (`temper-dir-stock.md`, 2) starts,
  amends and ends none: the stock names no roles.
- **A restart** compares the revision in force (3), and asks nothing
  for a role whose entry matches its file.
- **A person's act:** no `role start` (`../agent/standing.md`, 6); a
  party's amendment, cancel or success of a task an entry holds, by
  `temper ctl` or a page, is refused by the root before jig, naming the
  file, ``task 4210 is the role .temper/roles/triager.toml: change the
  file``; `temper ctl` prints it after its command's name, ``task amend:
  ...``. A stop and a release are any task's, so a role from a file is
  paused and resumed as any agent's task.

## 9. A refused act is tried again

- **Where jig refuses** a start, an amendment or a close, for room, for
  funding, for authority or as not offered, the root leaves that role and
  its entry as they were, keeps the refusal in memory, and asks again
  at the project's next period, at its next revision taken, and at the
  next start: under the same key while the revision in force is the
  same, since jig saves no refusal of these acts and judges one sent
  again afresh (jig's `jig/docs/design/domain/people/acts.md`, 3,
  *Keyed as a party's request*); under a new one at a new revision (3).
- **The owners are told,** as a stock fallback is
  (`temper-dir-stock.md`, 4): while a refusal stands, each owner of the
  project has one Needs you line for it, ``.temper/roles/triager.toml at
  C12: its role didn't start: WHY. temper tries again at the next period
  or landing`` (didn't change, didn't end), WHY jig's refusal as a
  person reads it, gone once the act is made or the file is.

## 10. Taking over the roles already live

- **While the record holds no entry,** as at the first revision taken
  under this build, each file with no entry, in its name's order, takes
  over a live standing role of the project (label 3) that no entry
  holds and no earlier file took: the one with the lowest number whose
  binding name is the file's `charter`, its scope's name where it is
  bound to a project's charter, else its charter's name at the newest
  settings (jig's `jig/docs/design/domain/engine/project-charters.md`,
  4), as `charter NAME` finds one (`../areas.md`, 3).
- **Taken over** by `AmendStanding` to the file, as 5 amends, its charter
  bound anew to the project's charter of its name: it keeps its person,
  its status and its history. Answered, its entry is written (2). A file
  that finds none starts its own (4).
- **A live role no file takes over** is left as it is, not from a file
  (2), until its person ends it with `task cancel` (the user,
  2026-12-07).
- **Why "while the record holds no entry":** nothing stored says which
  revision was the first under this build, and a record with no entry
  is that revision's state; a project that removed every file and lands
  one again finds its roles left as they were the same way.

## 11. Upgrades

- **The one stored addition:** `roles` takes its default, the empty
  list, in every row an older layout wrote, so dev.fabrig.ai's store
  opens on this build with no job (`../../draft/roles-as-code.md`, 8).
  The store test opens a store at the layout `temper/tests/codecs/deployed/`
  keeps.
- **dev.fabrig.ai's triager** (`../../draft/roles-as-code.md`, 8): at the
  first start of this build its record holds no entry, so
  `.temper/roles/triager.toml` takes the live triager over (10), bound to
  the project's charter `triager`, run by charter 13.

## 12. Testing

Focused, in a world with jig's core, the forge and the root, as the
root's project charters' tests run
(`temper/crates/temper-engine-domain/src/tests/project_charters.rs`):

- landing a file starts its role, the project's lowest-numbered owner
  its person, under the project's charter;
- an edit amends it and keeps its status; an edit of its charter's file
  alone reaches its next wake;
- a removal moves its live change to the owner, whose answer reaches it,
  and ends it;
- a rename ends one role and starts another;
- a revision with a fault, a forge failure and the stock change no role;
- a restart starts no second role, and asks again an act it lost;
- a party's amendment and cancel of a role from a file refused, naming
  it;
- a refused start told to the owners and made at the next period;
- a live role under charter `triager` taken over by `triager.toml`, and
  one no file takes left as it is.

## 13. Later

- **Areas' owners and the triager** name a role by its file's name
  (`../../draft/roles-as-code.md`, 10).

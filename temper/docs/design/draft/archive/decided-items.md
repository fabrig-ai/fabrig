# An agent's brief lists the items it may decide under

Draft, 2026-12-14, from a chat with the user. An agent that asks `decided`
whether it may decide for its person names the narrow item its choice falls
under, by number. Agents find those numbers only in the project's
`.temper/ways.toml`, so a project on the stock table, or a way whose
`[reaches]` lives in temper's build, gives its agents nothing to name, and
its narrow items, the stock's must-ask ones among them, never apply.

## 1. What happens

- **A narrow item applies only when named:** `decided`'s `under` is the
  number of an item with words of the call's kind, in the work's classes,
  or the project's for work of no way
  (`temper/docs/design/domain/agent/tools.md`, 7). A choice named under no
  item takes its kind's own class
  (`temper/docs/design/domain/forge/attention.md`, 6, *The judgement*).
- **Whose classes judge a call:** a goal's agent's or a standing role's own
  call, its work's classes, else the project's
  (`temper/crates/temper-engine-domain/src/route/decided.rs`, `work_classes`);
  a copy chat's, which answers a question its work asked it, the
  **asker's** work's classes, else the project's
  (`temper/docs/design/domain/copies/following.md`, 4). The judgement
  appends the project's path sets after the work's items
  (`temper/crates/temper-engine-domain-forge/src/away.rs`, `judge_work`).
- **The stock table has three such items:** 8, `findings`, "routine
  repairs after landing", at `Decide`; 9, `implementation`, "a product
  choice: what a person sees, reads or can do", and 10, `departure`, "a
  departure that changes what a person sees, reads or can do", both at
  `MustAsk` (`../../domain/forge/attention.md`, 6, *The stock table*). The stock ways write
  the same items out (`temper/docs/design/protocol/way-file.md`, 8).
- **Agents read them from the repository alone:** the stock chat's
  charter says to give "`under` where an item with words of
  `[defaults.reaches]` in `.temper/ways.toml` covers it", and the goal's
  agent's says "(a way's `[[reaches.narrow]]` or `[defaults.reaches]` in
  `.temper/ways.toml`)"
  (`temper/crates/temper-engine-service-stock/charters/chat.md`,
  `temper/crates/temper-engine-service-stock/charters/goal.md`).
  No brief section, tool description or `read_ways` answer shows a run its
  classes.
- **So the stock's items go unnamed:** in a project whose `ways.toml`
  writes no `[defaults.reaches]`, or with no `ways.toml`, or in work of a
  stock way, the items exist but no file the agent reads lists them. A
  product choice then goes unnamed and is judged as `implementation`'s own
  `Ask`, which a hands-off dial decides.
- **fabrig keeps its own table for this alone:** its
  `[defaults.reaches]` is the stock table but for two wordings. Dropping
  it would also give fabrig the stock item 8's `repair` act, which a
  written table can't carry (`temper/docs/design/domain/red-repairs.md`, 9).

## 2. Wanted

- **A brief section, "What may be decided for your person",** optional,
  in the brief of every run `decided` is declared to, by the same offer
  rule that declares the tool (`../../domain/agent/tools.md`, 7;
  `temper/crates/temper-engine-smith/src/calls.rs`): a goal's agent's and
  a standing role's where their charter and authority hold the control
  family, a stock copy chat's through its message family, and no coder's,
  reviewer's, asking or status agent's.
- **Its lines:** one per item with words of the table that judges the
  run's calls, as section 1 says: for a goal's agent or a standing role,
  its work's classes, else the project's; for a copy chat, each open work
  question's asker's classes, else the project's, one group per open
  question in its inbox as the brief is gathered, under the question's
  number, and one group for all of them where their tables are the same.
  Each line gives the item's number as `under` takes it, its kind, its
  words and its class in the Settings page's words: "decided", "asks", or
  "asks whatever the dial"
  (`temper/docs/design/client/pages/settings-workflow.md`). For the stock
  table:

  ```
  ## What may be decided for your person

  Give `decided` the number of the item your choice falls under as its `under`; a choice under none takes its kind's own class. Paths, your words and your person's dial can still make a call ask.
  - 8, findings: routine repairs after landing; decided.
  - 9, implementation: a product choice: what a person sees, reads or can do; asks whatever the dial.
  - 10, departure: a departure that changes what a person sees, reads or can do; asks whatever the dial.
  ```

- **Numbered as the judgement numbers them:** an item's number is its
  one-based place in its table, counted before the items without words
  are left out of the list. The project's path sets, which `judge_work`
  appends after a work's items, move no number. The class shown is the
  item's own; a call's `paths`, `Asks: always` and the dial can still make
  it ask (`../../domain/forge/attention.md`, 6, *The judgement*).
- **One source with the judgement:** the section reads the classes as the
  call's judgement does, through one function both use. The work's
  classes are its recipes' classes text (`WORK_CLASSES`), read from the
  task's context at brief time, as the root reads it for the `start`
  section (`temper/crates/temper-engine-domain/src/route/now.rs`,
  `start_brief`). The project's are the forge's `project_classes`. An
  explicitly empty work table lists nothing and takes no fallback. A work
  table missing or unreadable falls back to the project's, as the call
  does. A project with no home or no `ways.toml` has the stock table, and
  an unread project table lists nothing. No checkout is read and no way is
  resolved anew.
- **A snapshot:** the list is the brief's, as it is gathered. A call later
  in the run is judged by the newest table (`../../domain/forge/attention.md`, 5), so a
  number changed since then means what the newest table says. A copy chat
  woken by a new question gathers a new brief, listing it.
- **Its room:** about 300 bytes for the stock table; a table holds at most
  20 items of at most 120 bytes of words (`../../domain/forge/attention.md`, 6). It is one of
  the forge's brief sections (`temper/docs/design/domain/root-translation.md`,
  2.2), optional, taking no slot from a required section: where the
  brief's room or slots leave no place for it, it is left out, and where
  it is cut, the cut falls at a line's end and is marked, as the briefs'
  cuts are (jig's `jig/docs/design/domain/engine/briefs.md`).
- **Where nothing is listed,** no item with words in the tables that
  judge the run, the section is left out.
- **The stock charters point to it:** the chat's and the goal's agent's
  words about `under` name the section in place of `.temper/ways.toml`,
  and the stock's room pins move with them.
- **Nothing else changes:** no client page, wire record, `temper ctl`
  command or `read_ways` answer.

## 3. fabrig, afterwards

Once dev.fabrig.ai runs a build with the section:

- **fabrig's charter copies take the stock's new words:** its
  `.temper/charters/chat.md` and `.temper/charters/goal.md` are copies of
  the stock's, and a project's file is its charter whole
  (`temper/docs/design/domain/agent/project-charters.md`, 3), so they take
  the new words first.
- **Then `[defaults.reaches]` goes** from `.temper/ways.toml`, which keeps
  its `[[defaults.sets]]`. fabrig's items keep their numbers, 8, 9 and 10,
  and its budgets set's 11; item 8 takes the stock's words and its
  `repair` act, and item 9 drops "or what temper offers them". Work
  already started keeps the classes it recorded until it moves to a newer
  revision.

## 4. Out

- The `decided` call's form, the judgement and the classes' tables.
- How projects and ways write their tables.
- The client's pages, which show a project's classes already.

## 5. Tests

Focused and fuzzy suites only.

- **The section's lines:** for work of a way, the way's classes; for work
  of no way, a written `[defaults.reaches]`, the stock table (no home, no
  `ways.toml`), and an unread table (none). For each listed line, `judge`
  with `under` set to its number, and no paths, `Asks: always` or dial
  change, gives that item's class; a work with a matching path set keeps
  the numbers.
- **A chat's groups:** two open questions from works of different ways
  list two groups, and from the same table one; a question arriving later
  is listed in the next brief.
- **Who gets it:** a goal's agent and a standing role with the control
  family, and a stock copy chat with the message family alone, have it; a
  goal's agent without control authority, a coder, a reviewer, an asking
  and a status agent don't; a table with no item with words gives none.
- **Its room:** a brief whose slots or room are spent leaves it out; a
  cut through multibyte words falls at a line's end and is marked.
- **The stock's words:** the chat's and the goal's agent's charters name
  the section, and the stock's wake and brief pins hold their room.
- **fabrig's `.temper/`** without `[defaults.reaches]` judges clean, and
  its project classes are the stock table's items, 8 marked `repair`, 9
  and 10, with the budgets set at 11
  (`temper-engine-domain-world`'s `fabrig_ways`).

## 6. In steps

1. The design: `../../domain/forge/attention.md`, 5 (the section, its source and numbering),
   `../../domain/root-translation.md`, 2.2 (the section among the forge's), `../../domain/agent/tools.md`,
   7 (`under` names the section), `../../domain/copies/following.md`, 4 (a chat's groups), and
   the stock charters' words
   (`temper/docs/design/protocol/configuration/stock.md`).
2. The section, the shared reading of the classes, the stock charters'
   words, and their tests.
3. After dev.fabrig.ai runs it, section 3.

## Open questions

- **The section's title:** "What may be decided for your person".
  Recommendation: keep it; it says what the list is for, in the words the
  charters use.
- **Path sets:** list each set with its patterns too? Recommendation: no.
  A set applies through the call's `paths`, which every call gives, and
  its item has no words to name.
- **A question arriving mid-run:** a copy chat already running when a new
  work question reaches it lists that question's items only at its next
  brief. Recommendation: accept it; a chat answers a question in the run
  it wakes, and the call's judgement is right whatever the chat names.

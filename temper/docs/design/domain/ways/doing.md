# What a way's running task says

Provisional, 2026-12-12, from the requester's request of that day, with
no draft. A way's recipe may name the word its tasks show while they
run, `doing`: where it stands and its bound, which word a row of a
piece of work says at each step, how the work's record keeps it and the
engine sends it, and what stays temper's own. The member's place among
a recipe's is `../../protocol/way-file.md`, 3; the field the clients
read is `../../client/forge/parts.md`, 3; the pages that word it are
`../../client/pages/work.md`, 1, `../../client/pages/piece.md`, 2, and
the TUI's `../../client/tui/pages/status.md`, 1.

## 1. In one page

- **A recipe's word** (2): `doing`, a short lowercase text on an
  agent's or a person's recipe, a change's producer and gates among
  them; left out, the row says temper's generic word.
- **Which word a row says** (3): the engine resolves it from the work's
  recorded recipes and the change's row, and sends it with the row's
  change part; a change says its producer's word while it is built and
  its running gate's while it is reviewed; temper's own steps keep
  temper's words, and bars and counts count as before.
- **Kept with the work** (4): the resolution writes the words into the
  work's record, so no running task's word needs its way read again.
- **The stock ways** (5): implementers say "implementing", reviewers
  "in review"; a goal's own agent says nothing of its own.
- **Upgrades** (6): a key of format 1 that a build before refuses, so
  fabrig's own `.temper/ways/` take it only once dev.fabrig.ai runs a
  build that reads it.

## 2. A recipe's word

- **`doing`,** on an agent's recipe or a person's in a way's file, and
  on a gate recipe of `ways.toml`'s `[tasks]`
  (`../../protocol/ways-toml.md`, 1): the word the tasks made from it
  show while they run, "implementing", "translating", "in review". A
  change's producer and gates are agent recipes of their own, so a
  change takes its words through them (3).
- **Its value:** UTF-8, 1 to 14 bytes, with no control character and no
  capital letter `A` to `Z`, so that it stands among temper's own
  lowercase states; letters of other scripts are taken as written. Any
  other text is a fault at its line, wherever the file stands, since no
  file landed with the key before (unlike `line`,
  `../../protocol/way-file.md`, 2): ``.temper/ways/translate.toml:9:
  `doing`: 1 to 14 bytes of lowercase text with no control
  character``. A value of another type is the type fault every key has.
- **Why 14 bytes:** a piece's parts already draw "waiting on you", 14
  characters, in a row's state column, and 14 bytes are at most 14
  characters. On Home's In flight the state column takes its widest
  word, so beside a word as wide as "implementing" a line's title keeps
  room for about 57 characters at the 1366 × 745 cut, where temper's own
  states leave it 60 (`../../client/pages/work.md`, 1, *A line in
  flight*; chosen 2026-12-12).
- **Refused** on a change and on a gathering, which run nothing of their
  own, naming the recipe: ``.temper/ways/translate.toml:6: `doing`: only
  an agent or a person shows a word while it runs; `translate` is a
  change``; and in `[chat]` (`../../protocol/ways-toml.md`, 1.1), as any
  member the chat's recipe lacks, since a chat's rows say a chat's own
  states.
- **Left out,** the row says temper's generic word: "running" on a
  part's row, "moving" on In flight's line, and a change's step,
  "building" or "in review" (`../../client/pages/work.md`, 1).
- **One reader** (`../../protocol/way-reader.md`, 1): the judgement, the
  revision and the resolution read it alike, and the names table
  (`../../protocol/way-reader.md`, 1.3) gives it a row for an agent or a
  person, in a way's file and in `[tasks]`.

## 3. Which word a row says

- **Resolved by the engine, sent with the row:** the engine's root
  makes it with the row's change part, `ChangePart`'s `doing`
  (`../../client/forge/parts.md`, 3), from the work's recorded recipes
  and the change's row (4), never from a recipe's or a charter's name.
  A client words it as sent and never guesses one.
- **For a row's task T, the first that holds:**
  1. *T is a change of a way,* its row recording its way (`README.md`,
     6): while its step is `building`, its producer recipe's word; while
     it is `reviewing`, the word of the gate whose review runs, the
     change's live gate task, a floor gate whose review a way's gate
     shares (`README.md`, 7) taking that way gate's word, and where
     several run, the first in the change's `gates` order; none between
     two gates' reviews, or while its gates are cancelled and none runs.
     In any other step, repairing and resolving among them, none. A
     handed change has no producer recipe, so none.
  2. *T is a change's producer or gate task,* by the recipe the change
     recorded for it (`../../client/forge/parts.md`, 3, `recipe`): that
     recipe's word, from the change's way. A repair's, a resolution's or
     a catch-up's task has no recipe, so none.
  3. *T is made from its work's recipe,* an agent's or a person's that
     its line names: that recipe's word, read from the work's recipes as
     they stand, so that after a move to the newest revision
     (`README.md`, 9) a live task's row says its recipe's new word.
  4. Otherwise none: work of no way, a chat, a gathering, a change of no
     way.
- **Sent whatever the task's phase:** a client words it only where the
  row would say temper's generic running word or a change's building or
  review step (`../../client/pages/work.md`, 1, *A way's word*).
- **temper's own steps keep temper's words:** repairing, resolving,
  checking, queued, landing, waiting, paused, needing you, stuck and the
  endings are temper's landing machinery, the same in every way, so no
  way names them, and a word never stands in for one, whatever is sent.
- **Marked when it moves:** the row's task is marked when its word
  moves, as when its step does, so a watch sees a change go from its
  producer's word to its first gate's, and from one gate's to the next.
- **Bars and counts stay:** a gathering's or a goal's bar, In flight's
  bars and Home's Work tile count as before
  (`../../client/pages/work.md`, 1, *How a bar counts*;
  `../../client/pages/home.md`, 1.1): a word changes what a live row
  says, never how it counts.

## 4. Kept with the work

- **The resolution writes the words** (`README.md`, 4 and 6) as temper's
  parameters on the work's recipes, each text in the way file's own
  form, read back by the same reader to the same value:
  - *an agent's or a person's recipe that declares one:* a text of its
    own holding `doing`, a parameter beside its models text, and none
    where it declares none;
  - *a change's recipe:* its change text (`../../protocol/way-reader.md`,
    1.1), its `[producer]` holding its producer recipe's `doing` and
    each `[[gates]]` entry its gate recipe's, a way's or a default's,
    each written only where the recipe declares one and read as none
    where left out.
- **A change keeps its words on its row,** with its way's rule and
  gates (`README.md`, 6, *A change records its way*): its producer's and
  each way gate's, so its word at each step is read from the change's
  row alone, as its rule is.
- **An admitted child keeps its recipe's word** on the change's row,
  beside its task and recipe name, written at its admission: its
  producer's or its gate's, a way gate's or a default's, and none for
  a repair, a resolution or a catch-up. So a child's row (3, case 2)
  reads the exact word it was admitted with, though a way gate and a
  default share a name, or the producer's name is a final review's
  repair, and a later move of the work changes no word a change's own
  task or child says.
- **A task's own word** (3, case 3) is read from its work's recipes,
  which jig keeps on the work's record
  (`jig/docs/design/domain/tasks/recipes.md`, 3), by the recipe its line
  names: the engine asks jig for that recipe's word parameter by project,
  work root, recipe name and parameter number
  (`jig/docs/design/domain/tasks/recipes.md`, 8, *The application reads
  a recipe's parameter*), on each read and with no copy kept. A move
  that changes a recipe's parameters marks the live tasks made from it
  (`jig/docs/design/domain/tasks/recipes.md`, 5), so their rows say the
  new word. An ended task's word reads while jig keeps its work's record
  and is none once jig drops it; an ended row says no running word, so
  nothing a page shows changes. Nothing more is stored for it.

## 5. The stock ways

- **Their implementers and reviewers** (`../../protocol/way-file.md`,
  8): `build` in `change`, `goal` and `milestone`, of charter
  `implementer`, declares `doing = "implementing"`; `review` in
  `change`, and the stock defaults' gate recipe `review`
  (`../../protocol/ways-toml.md`, 1), of charter `reviewer`, declare
  `doing = "in review"`. A stock change says "implementing" while its
  implementer writes it and "in review" while its review runs. `land`'s
  handed change has no recipe that writes or reviews, and says
  temper's steps.
- **A goal's agent declares nothing,** so a goal's In flight line keeps
  "moving", and a milestone's gathering runs nothing of its own.
- **fabrig's own `.temper/ways/`** take the same words on `build` and
  `review` in `change.toml`, `goal.toml` and `milestone.toml` once
  dev.fabrig.ai runs a build that reads `doing` (6). Until then their
  changes say temper's "building" and "in review".

## 6. Upgrades

- **A key of format 1,** read first by this build
  (`../../protocol/way-file.md`, 11): a build before refuses it as an
  unknown key (`../../protocol/way-file.md`, 2), so a project landing it
  keeps its last good revision there.
- **fabrig's own files gain it only once dev.fabrig.ai runs a build that
  reads it.** The older build can't tolerate it: its reader refuses
  every name its table lacks (`../../protocol/way-reader.md`, 1.3), and
  the check before landing judges a change to `.temper/ways/` by the
  deployment's build (`../forge/temper-dir.md`, 4), so landing `doing`
  into fabrig's files sooner would be refused. The stock ways are
  temper's own files and ship with the build that reads them.
- **The work's records:** a recipe in a record written before holds no
  word, and a change text none on its producer or gates: each reads as
  none, and its rows say temper's words. The change rows' way and its
  gates gain their words, each with its default none
  (`temper/crates/temper-protocol-store-codec/schema/store-v25.schema`),
  a layout named by its fingerprint, no version moving
  (`skein/docs/design/data/codec/README.md`, 5). A record this build
  writes is read by every later one.
- **The clients' wire** (`../../client/forge/parts.md`, 3):
  `ChangePart` appends `doing` with its default, so a part of an engine
  before reads none, and a client words its rows from `step` as before.
  It moves the client wire's layout, its version frozen
  (`../../protocol/wires.md`, 9): a TUI of the build before finds
  temper's owner not served at its hello, and the web's bundle is the
  engine's own. The requester chose this wire change for this work on
  2026-12-12.

## 7. Testing

Focused, with fuzzy where it says.

- **The member** (2), in the way reader's crate and the judgement's:
  `doing` read as written and left out on an agent's recipe, a
  person's, a producer, a way's gate and a `[tasks]` gate; 14 bytes read
  whole, a 14-byte word of multi-byte characters among them, and 15
  refused at its line; empty, a control character and a capital letter
  refused at its line; on a change, on a gathering and in `[chat]`
  refused, each in its words; a value of another type refused as the
  type fault; its names-table rows read in their places, and the page
  `way-file` equal to the table's rendering. Fuzzy: any word within the
  bound is read whole, and a good file with its `doing` changed to a
  fault's form is judged with that fault and line.
- **The record** (4): a recipe's word text, and a change text with a
  producer's and gates' words, written and read back to the same values;
  a text written without them read as none. Fuzzy: any words within the
  bound, beside the change text's other members, read back the same.
- **The stock ways** (5) read and judge with no fault, `build`'s word
  "implementing" and the reviewers' "in review", the goal's agent none.
- **The engine's choice** (3), at the parts' maker: a change of a way
  says its producer's word while building and its live gate's while
  reviewing, a floor gate shared with a way's gate that gate's, none
  between gates; none while repairing or resolving, for a handed change
  and for a change of no way; a producer's and a gate's task their
  recipes' words; an agent's and a person's task of a way their
  recipe's; a recipe with no word, work of no way and a chat none; the
  row marked when the word moves from the producer's to a gate's and
  from gate to gate. Fuzzy: over any change state and live gate, the
  word is the producer's exactly while the step is building, a gate's
  only while it is reviewing, and none otherwise.
- **The clients' fallback** (`../../client/pages/work.md`, 1): a part
  with no word, and a shorter part of an engine before, word every row
  as before, "building", "in review", "repairing", "running" and
  "moving"; a part with a word words In flight's line, an opened line's
  task and a piece's part with it in place of the generic running word
  and the building and review steps, never in place of repairing,
  resolving, waiting, paused or needing you; the TUI's Your work in
  flight alike. Fuzzy: over any step, attention and phase, a row whose
  part sends no word says what it said before this word, and one whose
  part sends a word differs only where 3 lets it.

## 8. Later

- **Goal rows elsewhere:** the Goals page's rows, a goal's page, a
  milestone's rows of its goals and a piece's own facts line word a
  goal's state from its goal part or its line
  (`../../client/pages/work.md`, 1, *Goals*), and keep "running" though
  a goal's agent declares a word; no stock goal declares one (chosen
  2026-12-12). Carrying it there adds the word to `GoalPart` and
  `MilestoneGoal`.
- **The gallery's ways** (`../../protocol/way-gallery.md`) beyond the
  stock's own entries declare no word.
- **Pages that word jig's phase,** Tasks and a task's page, say where
  the scheduler holds a task, not what a way's task does, and keep
  jig's words.

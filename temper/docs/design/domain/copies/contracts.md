# Contracts of goal 24004

2026-11-30. The shapes the changes of goal 24004 share and no other area reads: binding on those changes, cited by none of the lasting design, and deleted by the goal's last change. What they build is `offers.md`, 2.1 to 3.3, `../documents/README.md`, 2 and 5, and `README.md`, 5.

## 1. The goals file's reader

In `temper-protocol-ways`, module `goals`, beside the way reader:

- `pub fn read(bytes: &[u8]) -> Result<Goals, GoalsFault>`: `offers.md`, 2.1's form and faults, nothing else; no way's recipe read (the budget a recipe gives is the engine's check at admission).
- `pub struct Goals { pub goals: Box<[Goal]> }`, in the file's order, 1 to 16.
- `pub struct Goal { pub name, pub title, pub after: Box<[name]>, pub budget: Option<amount>, pub words, pub line: u32 }`: `name` the reader's name type for a way's tasks, `amount` the type the way reader reads a recipe's `budget` into, `line` the heading's line from 1, `words` UTF-8 at most 4,096 bytes.
- `pub struct GoalsFault { pub line: u32, pub why }`, rendered `<documents>/goals.md:LINE: WHY` by whoever names the directory, `line` 1 where the fault is the file's own (no goal, a bound passed).

## 2. A delivery's goals

On the offer push's ask, beside the finish relation and the hook's identity (`offers.md`, 2): a member `goals`, one of `NotRead` (the default, what an older worker sends), `None` (the documents directory holds no goals file), `Read(Goals)` or `Fault(GoalsFault)`. The worker fills it at every delivery from the directory as that delivery saves it; the engine reads it only for an exit whose start is a gathering.

## 3. A work's documents started at an offer's

An input of the forge child's, made by the engine in the decision that admits an accept's act, for each work 3.2 or 3.3 of `offers.md` starts with documents: `StartDocuments { task, source, commit }`, `task` the new work's (an agent's, or a milestone goal's), `source` the chat's task, whose documents ref holds `commit`. It makes the work's documents record with `commit` as its head and the chat's ref as its source (`../documents/README.md`, 2). A change start takes none: it carries parameter 23 instead (`../documents/README.md`, 5).

## 4. The accept's act

A party's `Op::Delegate` of the accepting person, through the application's part, beneath the chat, one member carrying the way's resolved `recipes` (jig's `domain/tasks/recipes.md`, 3): jig names its requester `Party::Task(chat)` and its funder the person's `Funder::Pool`. A milestone's goals are then the person's ordinary `Op::Delegate`s beneath the gathering, each naming its `gathers` recipe, and its whole their `Conclude`.

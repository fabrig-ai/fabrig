# Copies: the goal's contracts

Provisional, 2026-11-29. The shapes goal P1's changes share and no
other area reads (`../../draft/pair.execution.md`, P1): names, numbers
and fields one change makes and another builds on. Each binds the
changes that cite it; a later revision adds compatible detail only.
What they mean is `README.md` and `offers.md`. The goal's last change
deletes this file and its status.

## 1. smith and jig

- **smith's charter:** `conversation: bool = false`, a field of
  `Charter` in `smith-charter/schema/charter-v5.schema`, beside `mode`,
  its default leaving every charter written before it Finite or Open as
  it was; `smith_domain_run::charter::Charter` gains it as
  `conversation: bool`. Admission refuses it on `Mode::Open` as
  `Invalid::MalformedCharter`.
- **jig's mode:** `jig-protocol-charter`'s `assignment` sets
  `conversation = true` exactly where the task's `flags.ended_by` is
  `EndedBy::Result` and `flags.conversation` is true; any other task's
  charter leaves it false.
- **jig's refusal of another party's words:** a variant of the people
  child's refusal, `NotRequester { person: u64 }`, `person` the task's
  requester's number, its English words `Only person N talks with this
  task.` in `jig-client`'s words.

## 2. Ways and the stock

- **Charter 17,** named `pair`, a stock charter
  (`../../protocol/configuration/stock.md`, 2 and 3).
- **The stock way** `pair`, `temper-protocol-ways/src/stock/pair.toml`,
  `../../draft/pair.md`, 4's file whole.
- **The copy's symbol:** resource symbol `2`, named `COPY_SYMBOL`, on a
  copy holder's template, beside `GOAL_BRANCH_SYMBOL = 1`; the forge
  resolves it (`README.md`, 2).
- **A copy holder's recipe parameter:** bytes parameter `2` of the
  recipe, named `RECIPE_OFFERS`, the UTF-8 name of the recipe its
  `offers` names, beside `RECIPE_CHANGE = 1`.
- **A handed change's text:** `handed = true` in the change text
  (`../../protocol/way-file.md`, 7.1), with no `[producer]`;
  `temper_protocol_ways`'s `WayChange` gains `handed: bool`.
- **A copy holder's template:** `flags.conversation` and `flags.listed`
  true, `flags.ended_by` `EndedBy::Result`, no tracking, resources
  naming `COPY_SYMBOL`, and an authority that allows no task beneath it.

## 3. The forge

- **The refs:** `tree_branch(home, root, b'p', task, None, …)` for the
  copy and `b'o'` for the offer, in the project's home; each a write
  holding of kind 1, exclusive, resolved from `COPY_SYMBOL` by
  `temper-engine-domain-translate`'s `Holdings::prepare`.
- **The copy's record:** a new live store family, the next unused live
  family byte at the change's base (54 at this goal's base), keyed
  `Key::Copy(u64)`, the holder's task, its value `Stored::Copy(CopyRecord)`
  in `temper-engine-domain-forge-vocabulary`, registered in
  `temper-protocol-store`'s schema, maps, keys and owner set, saved and
  restored as `LimitHold` is. Its first members, the refs' change's:
  `repository` (the home's tag), `base`, `copy_head` and `offer_head`,
  each `fixed 32`. Later members, each added with its default: `saved:
  option CopySave = none` (`at`, a time, and `outcome`, the worker's
  `Landing`); `next_offer: u32 = 1`; `offer: option CopyOffer = none`
  (`number: u32`, `commit`, `base`, `finish: FinishHook`, `title: bytes
  256`, `body: bytes 16384`, `repairs: option CopyRepair = none` with
  `change: u64` and `head`, and `state`: `standing`, `superseded`,
  `landed` or `retired`); `change: option CopyChange = none` (`task:
  u64`, `offer: u32`, `landed: bool = false`, `onto: option fixed 32`,
  and `commit: option fixed 32 = none`, the commit of the offer it last
  took, its opening's or a repair's);
  `due: option CopyDue = none` (`replay { from, onto }` or `repair {
  change: u64, head }`); `conflicts: list 64 bytes 4096 = []`, the files
  of a replay that conflicted; `asks: list 4 u64 = []`, hold revisions;
  `saves_after: u32 = 0`, the saves settled since the standing offer's
  commit, reset by each new offer.
- **Change parameter 20:** a number parameter on a handed change, the
  holder's task; no other change carries it. Parameter 19 holds
  `OFFERREF:COMMIT` as an opened change's source does.
- **A handed change's finish pin:** the engine's stored change source
  appends `finish: option` the accepted offer's base, with default none, set
  from the creation's acknowledgement only where the offer's relation is
  `other`. The change's stored delegate enum appends a finish-job variant,
  so that the change runs kind 5, and tries it again, from the commit and
  base it took, whatever later deliveries do to `CopyRecord.offer`. A
  repair's update runs the same variant.
- **A change held for its copy:** hold cause `Cause::Copy { holder: u64 }`
  in `temper-engine-domain-forge-change`'s boundary.

## 4. The worker's wire

`temper-protocol-worker-wire/schema/worker-wire-v1.schema`, family 12,
its version frozen; each addition appended, with its default:

- `record Target { branch: bytes 1024 expected: option fixed 32 }`.
- `Writable` gains `offer: option Target = none`, the offer destination.
- `Repository` gains `copy: bool = false`: a copy's repository, whose
  prepare keeps ignored files, whose checked delivery after a save takes
  the saved commit, which pushes a checked delivery to `offer` after
  `push`, and whose push may rewind under its lease only from a replay
  start.
- `record Replay { branch: bytes 1024 from: fixed 32 onto: fixed 32 }`,
  and `Start` gains `replay: Replay`.
- `enum FinishHook { same, other, none }` and `record OfferFacts { title:
  bytes 256 body: bytes 16384 finish: FinishHook }`; `Admit` gains
  `offer: option OfferFacts = none`, sent only on a checked delivery's
  push to `offer`, and `rewind: bool = false`, sent only on a replay's
  push.
- `Left` gains `replayed: list 64 Replayed = []`, `record Replayed {
  tag: u64 conflicts: Files }`, a replay that conflicted. Each
  conflicted repository keeps its tag; its conflicts are the prefix of
  whole paths that fits jig's `Work.left` envelope (65,536 bytes), the
  rest left to the checkout, which holds every conflict.
- **The finish job,** kind 5, declared by a worker that runs it: its
  workspace items one repository, its start `commit` at the offer's
  commit, `Writable.pin` the offer's base, and `push` the change's
  branch with `expected` the repair's start head where it pushes; its
  request `record FinishRequest { hook: bool push: bool }`; its answer
  `enum FinishAnswer { passed: Pushed, refused: Diagnostic, changed:
  Files, stale }`, `record Pushed { commit: option fixed 32 }`.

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

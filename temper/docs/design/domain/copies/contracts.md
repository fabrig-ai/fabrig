# The chat's goal: shapes its changes share

Goal 24002's contracts, from `../../draft/one-door.execution.md`, C1:
the names and shapes that more than one of its changes build on, beside
`README.md` and `offers.md`, which hold the lasting design. It goes with
the goal's last change; nothing lasting cites it.

## 1. The ways' reader

In `temper-protocol-ways`:

- **`Way::takes`:** the way's `takes`, a list of `Take`, its values
  `Diff`, `Branch`, `Words` and `Documents`, in the file's order; empty
  where the file has none. This build reads `Diff` alone; the others are
  refused by name (`../../protocol/way-file.md`, 3.2), so no `Way` holds
  them.
- **`ExitKind`:** `Landing` or `Delegate`, and `exit_kind(&Way) ->
  Option<ExitKind>`, none where the way has no `takes`
  (`../../protocol/way-file.md`, 4.4).
- **The chat's recipe:** `ways.toml`'s values gain `chat: Recipe`, the
  stock's where the file has no `[chat]`; and the stock's `[chat]` is
  read from the stock `ways.toml` text by the same reader
  (`../../protocol/way-file.md`, 6.1 and 8).
- **`Exit`:** `{ name, headline, line, kind: ExitKind, takes }`, the
  name and words as the way's file gives them, and `exits(...)`, the
  exits of a catalogue of offered ways in `offer`'s order, the one
  function every reader of a chat's exits calls (the brief, a delivery's
  admission, an accept, the copy's read).

## 2. The chat's record

- **jig's recipes,** named `chat`, one recipe, `chat`, the start; their
  source and revision as a way's (`../ways/README.md`, 4); no
  `RECIPE_OFFERS` parameter. A record that holds `RECIPE_OFFERS` on its
  start recipe is a stock Pair's of the build before (`offers.md`, 8).
- **`chat start`'s answer** names the chat's task, then `chat: SOURCE`.

## 3. The offer's members

`CopyOffer`, in temper-engine-domain-forge-vocabulary's `copies.rs`
and the store family 25's schema, gains, each with its default so a
record of the build before reads:

| Member | Its value | Default |
|---|---|---|
| `way` | the exit's name, as the offer was made for it | none: an offer of the build before |
| `revision` | the repository revision number the exit was read at, 0 for the stock | 0 |
| `recipe` | the exit's start recipe's change text, as the resolution writes it (`../../protocol/way-file.md`, 7.1) | empty |
| `spend` | that recipe's `budget`, where it sets one | none |
| `prompt` | the prompt's bytes (`offers.md`, 2) | empty: computed as it is read, as the build before did |
| `hook` | the `deliver` hook's object id in the offered commit's tree, 40 or 64 lowercase hex digits | none |

The receipt's outcome is not stored: an offer is only made by a passing
check.

## 4. The worker's facts

`OfferFacts` on the worker wire's `Ask::Admit` (`temper-worker-wire`,
`worker-wire-v1.schema`) gains `way: option bytes = none`, the delivery's
`way` field as the agent gave it, and `hook: option bytes = none`, the
`deliver` hook's object id as in 3. The engine's decoding carries both
into the forge's admission facts beside the title, the body and the
finish relation.

## 5. The delivery's field

The chat's `deliver` takes `title` and `body`, as today, and `way`, an
optional field of at most 32 bytes (smith's `protocol/charter.md`, 2.1),
added where temper assembles a chat's run charter, for a run whose
repository is a copy's.

## 6. The brief's section

Each turn of a chat carries a brief section titled `Exits`, from 1's
`exits` at the project's newest good revision: one line per exit, in
order,
``- `NAME`, a landing exit: HEADLINE. LINE Deliver with way `NAME`.``,
the line left out where the way has none; or, with none,
``- None: this project's ways offer no exit, so nothing you deliver can
be offered.`` The `chat` charter's words name the section.

# Contracts: a role's grant

Provisional, 2026-11-29. The shapes goal W5's changes share and no other
area reads (`../../draft/design-economy.md`, 4.3): the reader of a
standing role's grant, whose lines are `../../protocol/way-file.md`,
7.2, and whose meaning is `README.md`, 10. The goal's last change
deletes this document and its status.

## 1. The grant's reader

In `temper-protocol-ways`, beside `read_way` and `read_change`, every
item public from the crate's root:

- `Grant { ways: Box<[Name]>, values: Box<[GrantedValue]> }`: `ways` in
  the order written; `values`, `May set:`'s in order, then `May
  tighten:`'s.
- `GrantedValue { value: GrantValue, tighten: bool }`: `tighten` true
  for a value of `May tighten:`.
- `GrantValue`: `Ci`, `UpToDate`, `Approvals`, `Llm`, `Producer`,
  `Questions`, `Priority`, `Deadline`, the eight names of 7.2 in that
  order.
- `read_grant(words: &[u8]) -> Result<Option<Grant>, Box<[Fault]>>`:
  `None` where the words hold no `Ways:` line; else every fault of 7.2,
  each with an empty `path`, its `line` the words' line from 1.
- `write_grant(grant: &Grant) -> Box<[u8]>`: the lines alone, each ending
  in a line feed, which `read_grant` reads back to the same `Grant`; the
  caller puts the blank line before them.
- `Grant::gives(&self, value: GrantValue) -> Option<bool>`: `None` where
  the grant doesn't name the value, else `Some(tighten)`.

`Name` is the crate's name, `Box<[u8]>`; `Fault` is its fault. The
engine's refusals and `temper ctl` print a grant's fault as ``line N:
WHY``, the first where there are several.

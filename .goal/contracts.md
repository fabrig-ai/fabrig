# Contracts between this goal's changes

Binding while the goal runs; the code holds them once its changes land.
The lasting design is `temper/docs/design/domain/agent/room.md` (4),
`temper/docs/design/protocol/temper-dir.md` (8, 8.1) and
`temper/docs/design/domain/forge/temper-dir.md` (4, 5).

## 1. The charter a settings change would make, as its runs carry it

Made by the change that prices the models runs carry; read by the change
that judges every project's `.temper/` at a settings change.

- In `temper-engine-domain`'s `room` module (`src/room.rs`, beside its
  re-export of `temper-engine-domain-room`), one function, named
  `carried_charter`: charter `number` as `Current::made_charter(number,
  false, items)` assembles it, resolved by jig's
  `settings::charters::resolved` over `settings::catalogue::overlay(current,
  false, items)` and the limits the change would make. With no items it
  is the charter runs carry now. None where the charter is gone or
  resolves to no model.
- Its parameter types are the implementer's; its name, module and
  meaning bind. Every entrance's room check and the prospective
  deployment's charters call it, and nothing else resolves a charter for
  a check.

## 2. The sign-off's force, in the forge

Made by the change that turns the owners' sign-off on by default; read
by the change that covers hooks.

- `temper-engine-domain-forge`'s `Domain` answers, for a project and a
  forge, whether the sign-off is in force there
  (`temper/docs/design/domain/forge/temper-dir.md`, 5): kind 4's
  `temper_dir_sign_off` on, and the root's word at the start that an
  owner can sign on that forge. One method, named
  `temper_dir_sign_off_in_force(project, forge) -> bool`; every reader
  of the sign-off asks it, never the setting alone.

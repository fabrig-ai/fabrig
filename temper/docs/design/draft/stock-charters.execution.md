# stock-charters: execution

2026-11-12. How [stock-charters.md](stock-charters.md) gets built. It designs nothing: each milestone writes its own design from the draft as it runs, and lands whole. Plans use the focused and fuzzy suites alone.

## 1. The milestones

| Milestone | Draft parts | Owner | Needs | Its walk | State |
|---|---|---|---|---|---|
| S1, the stock from files: the stock's texts (`archive/stock-charters-texts.md`, 1) moved verbatim into `temper/crates/temper-engine-service-stock/charters/`; the assembly (`stock-charters.md`, 2); charters 5 and 2 built from them in place of the coordinator and coding texts; the foreman gone, its whole reach, the reference's charter 6 and its charter 5's route with it; kind 9's words; the stock's room raised to hold them, measured | 2, 3, 8, 9 | temper/migration | nothing | after landing: a goal on a fresh box runs on the stock, its designer and a coordinator's wake each reading their parts | landed; its walk after landing not yet run |
| S2, overlays: jig's overlay, checked whole, laid over each start's defaults, and carried through proposals, revisions and restores; temper's room judgment over the charter it makes; `settings apply`'s overlay items, their directories, and files stacked in one call; `settings show`'s marks and literal export; the reference's overlays in place of its editions 5 and 2, and its charters 7 and 8 gone; fabrig's texts (`stock-charters.md`, 10) moved verbatim into `temper/docs/charters/fabrig/`, with its `settings.json` | 2, 4, 5, 6, 8, 10 | temper/migration | S1 | after landing: the switch below | landed; the switch not yet made |
| The switch: dev.fabrig.ai's projects' policies without charters 6 and 7, then one decision setting both sets' overlays, dropping charters 6 and 7 from the rules and policy 1, and resetting them; the charters and generator kept outside this repository deleted once it holds; `dogfood-hacks.md`, 2.10 removed | 5 | temper/migration | S2, deployed | the next goal on dev.fabrig.ai runs on the stock with fabrig's overlay | not started |

## 2. Order

- **S1 first:** S2 assembles an overlay's directories by S1's rule.
- **S1 on dev.fabrig.ai** only once nothing stored there names the foreman's route. Until the switch, dev.fabrig.ai runs its stored charters, which S1 leaves alone.
- **The switch once S2 is deployed.** The deployment's own set is written for it from the lines its stored charter 2 carries for its machines and programs, keeping only what holds on its workers, as rules rather than a pointer. This repository names none of it.

## 3. Notes

- **The texts move verbatim.** A milestone that finds a line wrong for the code it builds fixes it and says so in its report.
- **Drafts it supersedes:** once S1 lands, the foreman lines of `goal-as-designer.md` (its roles table) and `configuring.md` (its question bound and its room) are rewritten by hand, as documentation, with their status files; `reference-code-production.notes.md` keeps N1's reasons.
- **The citation checker** reads `temper/docs/charters/` as it reads any documentation.

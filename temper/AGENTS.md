# temper

The application, built on skein, smith and jig. Start from `temper/docs/design/README.md`, which says where each part lives.

- **`temper/docs/design/testing/README.md`** is how the testing strategy applies to temper.
- **`temper ctl` reads stdin:** in a script, give each call `</dev/null`.
- **Dogfood hacks:** a plan adding a temporary change for running our development on temper adds its entry to `temper/docs/development/dogfood-hacks.md`, in the same landing.
- **Journey pages** under `temper/docs/design/client/web/journeys/` and `temper/docs/design/client/tui/journeys/` are written by the journeys' writer alone. A change edits only a journey's sources (`README.md`, `walk`, `scripts.json`); read `temper/docs/design/client/journey-writer.md` before touching one.
- **Look requests:** a commit on the person's `look-requests` or `tui-requests` branch with a `Look-request: NAME` trailer asks for a change of the look, and may add a walk; whoever lands one follows `temper/docs/design/client/web/look-requests.md`, every step and its account.

# landing-liveness: status

2026-11-30. Where the design lags or departs from [landing-liveness.md](landing-liveness.md).

- **Design lags:**
  - 8: the conversion of the previous build's asks drops the oldest landing's asks other than `landed` past the change's queue bound of 16, each logged, rather than putting every one in the queue (`../domain/landing-members.md`, 3.2 and 4.2).
- **Design departs:**
  - 4.2 and 8: a cohort carries no number of its own: the releasing decision stores, on each change it makes ready, that it settles into its train, an optional flag false by default, since the only thing that groups candidates is their train, which each change already names (`../domain/landing-turn.md`, 2; `../domain/landing.md`, 12). The forming goal's design (`landing-liveness.execution.md`, 1).
  - 5.1: a held landing is not checked, whoever holds it, not only a person: a held task takes no step, its hold names its way out, and the step after its release checks it (`../domain/landing-liveness.md`, 2.2). The goal's designer, 2026-11-26: the hold, a person's or one with its own bound, already says how it ends, and the check never overrides it.
- **Open:** none.

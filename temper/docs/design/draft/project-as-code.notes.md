# project-as-code: notes

Reasons for [project-as-code.md](project-as-code.md), from the chat with
the user on 2026-12-06.

- **N1, the user's ask:** what Ask temper should be, now that ways and
  what reaches a person are code in `.temper/`; whether "where is this
  goal at?" and "make this model the chats' default" are one concern or
  several; and project settings beside deployment ones, for one person
  owning a deployment with a project or a few, permissions kept simple.
- **N2, four homes:** a value lives in one of four places, each changed
  its own way: `.temper/` by a landing, the store's deployment settings
  by a proposal an owner accepts, a person's own by that person, and
  `temper.toml` by hand with a restart. A request such as "Claude Opus
  5.5 at xhigh for chats" could be the project's `[chat]` recipe, the
  deployment's chat charter or the person's own, so Ask temper's first
  job is to place it. The user chose that a project's settings have no
  exception: "project = code, deployment = store" is a rule a person
  learns once.
- **N3, the route:** the user can think of no use for `none`
  ([project-as-code.md](project-as-code.md), 3). `[reaches]` and the dial already decide what an agent settles for
  a person, question by question.
- **N4, the guards:** of three ways to keep a landing from loosening its
  own guards, the user took the guards in the file, judged from the
  base, with the sign-off in the file too. The others were the guards
  as the deployment's settings, and the guards as the project's last
  stored settings. Judging from the base means no change is judged by
  the rules it writes, and the sign-off, on in the stock's, puts an owner
  in front of every change to `.temper/` while it is on, the one turning
  it off included.
- **N5, a broken `.temper/`:** the user asked that a project fall back to
  what temper ships with no `.temper/`, which always reads, and that a
  project with no `.temper/`, taking temper's stock, is a valid one. The
  draft keeps the last good revision first, since it is the project's
  own and was checked, and the stock where none reads.
- **N6, the restart:** the user asked whether the restart can go, and
  that until then the pages say a restart is needed. A train and a
  proof keep the gates they formed with, so a landed revision can be
  taken at the next train rather than the next start.
- **N7, the caps:** the user chose (2026-12-06) that the hooks' ceiling
  and the live copies a person may hold leave the project for the
  deployment's limits, kind 22: each caps what one job or one person
  holds of the deployment's workers, so it is the deployment's to give,
  and kind 22 already takes a ceiling read at each use with no restart.
  The other spend-like members, `copy_idle_ask_seconds`, `findings`,
  `repairs` and `landing_attempts`, say how often a project's work asks,
  retries or repairs, and stay its method in `landing.toml`.
- **N8, goal 37099,** "Answered where asked", reshapes `up`'s chain:
  each hop, from implementer to designer to the requesting chat to its
  person, answers or asks its own requester by a question of its own.
  The user judged it apart from this draft, which removes `none` alone
  and takes `up` as that goal leaves it.
- **N9, the move by hand** (the user, 2026-12-07): dev.fabrig.ai is the
  one deployment to move, and its owners control it. The one hard
  requirement is that its store opens on each new build; every other
  step of the move, settings and files included, its owners take by hand
  at the redeploy. So no code writes stored kinds out as a file or sets
  a limit's override from a stored value, and fabrig's `landing.toml` is
  written from the values its owners read (4.3). `repairs` was turned on
  on purpose, by an accepted proposal, so the file keeps it on.

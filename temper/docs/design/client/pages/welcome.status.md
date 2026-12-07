# welcome: status

2026-12-07. Where the tree's code lags or departs from [welcome.md](welcome.md).

- **Not yet:** 1, *"Try the playground"*, and 2, *The playground's start*
  and *`NewChat` in the playground's project*: the client still opens
  `NewChat` as the start's wait page and draws the start there
  (`temper-client-domain`'s `playground.rs`, `setup()`; `temper-client-view-work`'s
  `pages/new_chat.rs`), not the welcome's busy and failed card.
  [in flight: change 38058]

- **Not yet:** 2, *The arrival guide in colour*: the guide draws its tours
  as `.temper-playground-list` rows with outlined Start buttons, and has no
  head mark, no "Take a tour" and no quiet "Start over"
  (`temper-client-view`'s `playground.rs`). [in flight: change 38057]

- **Not yet:** 2, *The arrival guide in colour*: `temper.css` has none of
  the request's rules for the head, the cards, their tints and icons, the
  terminal strip, the foot or the dialog's edge. [in flight: change 38059]

- **Not yet:** 2, *The dialog*: the guide opens with the focus on its ×,
  ringed after a key or a reload (`skein-ui-web`'s `page/web.rs`,
  `finish_writes`). [in flight: change 38056]

- **Not yet:** 1: two endings leave nothing under "Model none yet"
  (`temper-client-view`'s `pages/connect_model.rs`, `welcome_end`), and no
  test holds either: a sign-in `Made` or `Renewed`, not declined, with no
  account usable, since `accounts-words.md`, 1 has no words for it and no walk has ended so
  (`../README.md`, section 5); and any ending where `me` offers no ChatGPT plan's sign-in,
  since the function finds that way before it draws the ending's words.

- **Not yet:** 1: for a person whose role does not hold the deployment's forges, the model
  alone deciding;
  `temper-client-domain`'s `pages/welcome.rs` `decision` reads a
  refused `forges` watch as no forge, so a usable model opens Forge.

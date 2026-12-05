# view: status

2026-12-05. Where the tree's code lags or departs from [view.md](view.md).

- **Not yet:** 5, *In the terminal*: the page watches no task a `start`
  call names [in flight: change 35162].
- **Not yet:** 5, *In the terminal*: the TUI draws a delegate as a card
  after the window's last line, and no line at its call or its end [in
  flight: change 35164].





- **Not yet:** 6: the *dated* form, `TimeForm::Dated` [in flight: change 784].
- **Departs:** 1: at 760 px and under, `temper.css` hides the accounts' and the
  playground's banners on every chat's page and `NewChat`
  (`#app:has(> .temper-session) > .temper-accounts`), where the section draws
  them there, because the request `ui-phone` of 2026-11-05 has those pages whole
  at `100dvh`, which a banner above them would cut. With no usable account "No
  model yet · Connect a model" still stands above the composer; no line says there
  that the playground is running or leaving. Seen by reading; no test holds it.
- **Not yet:** 4: no manual proof on record shows long messages reading
  whole and the over-bound composer in a browser and a real terminal. The request
  `long-words` leaves that proof after landing and adds no browser story because
  the tier is over budget. The joined client's world now reads 66 messages of
  538 and 1,149 bytes through the real engine and link on a chat and an agent's
  page (`sixty_six_long_messages_read_to_their_start`,
  `an_agents_page_reads_long_lines_through_older`); a fresh walk of the reported
  browser history remains unrecorded. The decoder's 512-byte field bound and a
  malformed answer treated as unreachable account for that chain, so its cause
  is no longer unknown.
- **Design departs:** `pages/goal.md`, 2, `view.md`, 6, and `pages/settings.md`, 2, from the request `ui-away`
  of 2026-11-05, each decided by its plan's cut, for the user to see:
  - 6: every clock in the browser reads in the person's zone, where the request
    asks it of one clock, because `TimeForm::Clock` is one form. The offset is read once, at start,
    so a change of daylight saving shows at the next load. The terminal stays universal (`README.md`, section 5).
  -  "Limits" focuses What reaches you's heading, by a count in `Pages`, and a
    browser brings it into view. `#away` is no anchor: `Address` holds none, so no
    address reaches the section.
  -  "That was overturned already." is words the request does not name.
  -  a row whose task has ended says "landed…" or "ended…", overturned or not,
    its took still struck, where the request's list has "Overturned: it asks you
    again" first: a refused message leaves the row marked, and its task won't ask.

- **Design departs:** 1, from the request `ui-small-1` of 2026-11-06,
  item 1's unconditional used-link explanation: the engine remembers the
  last 8 used or expired links only until restart. A forgotten used link
  reads "This link isn't from this temper. Use the one its terminal
  printed." The plan chose bounded memory rather than stored history
  (jig's `protocol/client/sign-in.md`).



- **Design departs:** 4, from the request `long-words` of 2026-11-06, by its
  plan's cut: an edit past `long_text`, 131,072 bytes, keeps only its UTF-8 prefix
  and the count of characters beyond it in the domain (`pages/composer.rs`,
  `held`). A mounted browser field keeps the full edit until its value count
  changes; a new drawing and the terminal have only the prefix, where the request
  has nothing typed dropped or kept stale. The cut bounds the client's kept edit;
  `README.md`, section 5 keeps retaining the whole beyond that bound open.



- **Design departs:** 1, from the look request `outside-pages` of 2026-11-08,
  decided by its plan's cut: the top bar's link region holds the link's state in
  every state, "Signed out", "Connecting" and "Live" among them, where the request
  draws none of these, and the browser shows it only while it says "Offline", by a
  rule the request's overlay lacks. The terminal's first line prints the region's
  word (`line.md`, 4), and the story worlds read "Live" there.

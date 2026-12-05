# Work and Goals

## 1. The page

- **Work** (`../../draft/surfaces.md`, section 5; the whole story's
  `web/whole-story/work.html`, and `pair/work.html` and `team/work.html`
  beside it for what Pair and Team hold): `Work { project, filter }`, at
  `/projects/<project>/work`, one list of the project's work, under way and
  lately done, a project page in the rail's frame, a column as Home's, at
  most the one column's width (`../web/look.md`, 7) and centred, its parts 60 px apart, 32 on a phone. Its
  address carries no pick (`../web/addresses.md`, 1). Goals, Changes and
  Waits keep their own pages and addresses. Landed links to Changes.
  - **Its reads** are the three lists it joins, each as its
    own page reads it: the goals' (*Goals*: the goals' query, the whole live
    group and the ended group read, each row with its goal part, and the
    project's needs);
    the changes' (*Changes*: the subject `changes`, each row naming where it
    came from and who signed it, `../forge/records.md`, *A project's
    changes*); and the person's chats' (*The Chats page*: the chats' query, each
    row with its chat part). Work also watches `status` for the landing
    line, in the same batch, without sending `Looked`. No read is made
    for a folded row
    (`../forge/parts.md`, 5). Work under each filter, `Goals` and
    `Changes` open the same three, and a move among them keeps them open, as a
    move of Goals' filter keeps its reads; leaving them for any other page
    closes them. With the goals' read, the project's milestones open and
    close, each row with its milestone part (`milestone.md`, 1).
  - **Complete live lists.** Goals, the person's chats and the project's
    milestones each use the complete live task reader (`tasks.md`, 1.1).
    Follow cursors only when that list's watch is cut, at its own pace.
    Placement, the headings and the filters count from the complete live
    lists, not the watch windows; Home's Work tile counts the same cards
    (`home.md`, 1, *Its tiles*). A cut first delivery is not an answered
    live list for those counts or placement. On refresh the previous
    complete live rows stand until replaced; a failed traversal is not a
    replacement. Ended reads and their marks stay independent, and do
    not set up a live traversal on their own. When there is both a live
    and an ended copy of a task, count it only once, as live.
  - **Its budget** (`../../draft/archive/page-round-trips.md`, section 2): a cold
    open of Work, a reload among them, under each of its filters (All,
    Goals' four, Changes), is drawn whole in two waves and two
    requests after its page and bundle, whatever the project's size: the
    stream, whose hello brings `me` (`../root.md`, 1.4), then one batch
    (jig's `protocol/client/default-http.md`, 6) carrying every read and
    watch the frame and the page open.
    - *A wave* is every exchange the client has sent that waits for an
      answer, all answered at once; a page drawn whole that sends nothing
      more has taken its last. *Requests* are the stream's opening and
      each exchange, a batch one.
    - *Drawn whole* is every row of the page's windows, with everything
      its folded line draws, and the frame's rail and bar.
    - *Outside it:* the cursor reads of a cut live list (*Complete live
      lists*), after its watch says it is cut; a person's acts ("More
      goals", opening a goal, choosing a filter); values the stream brings
      later; a lost connection's retries; answers busy; and, on a reload, the keyed
      requests the small store kept, which leave on their own routes
      beside the batch, with their keys, and hold nothing of the page.
    - *One constant beside the page:* `temper_client_domain::pages::work::BUDGET`,
      a `temper_client_domain::pages::Budget { waves: u32, requests: u32 }`,
      `Budget { waves: 2, requests: 2 }`, the record a later page's budget
      takes too (`../../draft/archive/page-round-trips.md`, section 10).
    - *What holds it.* Nothing leaves before the hello but the stream
      (`../root.md`, 1.4); a reload's kept keyed requests leave once
      the hello's `me` confirms their party (jig's
      `client/domain/client/small-store.md`, 1), beside the batch. Within
      the budget nothing waits for another answer: no read per row
      (`../forge/parts.md`, 5); no ended
      group, needs or setting read again on opening (`../forge/parts.md`,
      6; *Goals*, below; `settings.md`, 1); and nothing the page doesn't
      draw: no `Subject::Chips` watch of the chats' goals, which the
      Chats page alone draws (`chats.md`, 1), and no `deployment` watch,
      which only a page judging a model usable reads
      (`../forge/family.md`, 7). The session's own reads and watches
      (`../root.md`, 1.4) and the project's settings' reads stay
      open whatever the page and ride in the same batch: the frame draws
      from most of them, and closing the others on Work only to open them
      again on the next page would cost requests that keeping them
      doesn't.
    - *The page's members in the batch* come in its sections' order, the
      same under every filter since the filters share their reads: the
      goals' watch, their ended read and the project's needs watch; the milestones'
      watch and ended read; the chats' watch and ended read; then the
      changes' watch, with `status` on Work. The frame's and the
      session's come before or after them.
    - *Its test,* focused, in `temper-client-view`'s suite: the linked
      client root (`temper_client_domain::Domain::new`) and the view, with
      an engine double that answers every exchange of a wave at once and
      sends each opened watch's first value over the stream, counts a cold
      open's waves and requests until it is drawn whole and sends nothing
      more: on a small project and on one at the client's bounds (32
      goals live and ended, 16 chats, 16 milestones with their goals, 64
      changes queued and landed, or each list's bound
      where the client's limits give another), both within `BUDGET` and
      equal; under each filter, Goals' Needs among them; read by the
      deployment's owner with a playground running, the frame's most; and
      a reload with kept keyed requests, the page within `BUDGET` and the
      kept requests on their own routes beside it.
    - *While open* (`../../draft/steady-pages.md`, sections 4 and 7): a
      delivery starts no read but what its own document asks, a cut live
      list's window moving (*Complete live lists*), an ended group's mark
      moving (`../forge/parts.md`, 6), a card left off
      (`needs-you-state.md`, 1, *The needs' rows*), or a row the person
      opens; and what one settling starts goes in one exchange
      (`../../draft/archive/page-round-trips.md`, section 3). So Work under each
      filter, and Home (`home.md`, 1, *Its budget*), send no request
      across a run of deliveries that move neither what they draw nor a
      live tail, and at most one exchange for a change in a whole list or
      a new need. Cursor reads use the cut live list's own pace. Its tests
      are focused, beside the budget's, on a small project and one at the
      client's bounds, on Home, Work, Goals and Changes, each opened whole
      and then delivered to: equal values of every watch it holds, the
      rail's `inbox` among them, with no request; a list's row changed and
      a need added, each drawn after at most one exchange; and a need
      replaced past the rail's window, drawn from the project's needs
      watch with none.
    - *Beyond the window:* in a focused joined client and engine world,
      start nine equal-priority live goals in a project with an eight-row
      window, open Home's Dashboard, then start a tenth goal on its own.
      The watch's head stays put. Home's Work tile goes from nine to ten;
      Work's In flight places the new planning goal on its own card and
      Goals' Under way lists it.
    - *Shown again* (`../../draft/steady-pages.md`, sections 6 and 7): a
      tab shown draws what it holds in that turn, with no "Offline" and
      no "Behind" for a stream it let go. Kept, hidden, its deliveries are
      taken and nothing is drawn until it is shown, then once. Let go,
      it comes back in two requests and two waves, as its cold open: the
      stream, then one batch reopening every watch the frame and the page
      hold, each naming the digest of the document it holds (jig's
      `client/domain/client/watches.md`, 2); no read is made again but
      what a document that moved asks, as *While open* says, and what is
      answered unchanged draws nothing new. A stream that fails to come
      back is a lost connection's, outside it. Its tests are focused,
      beside *While open*'s, on Home and Work, on a small project and one
      at the client's bounds: let go and shown with nothing changed, the
      two requests and every opening naming its digest, the page's text
      as before and the rail's word "Live" at every turn; let go with a
      list's row changed and a need added meanwhile, both drawn from that
      batch's deliveries; and the shell's, kept and hidden, no drawing
      across a run of deliveries, then one at shown
      (`../web/shell.md`, 1).
  - **Its head:** the kicker "PROJECT · Work" and the count heading,
    "Four in flight, 23 landed in the last 24 hours." Numbers one to nine
    are words, then digits. Omit a part at zero; with both at zero,
    "Nothing in flight yet." The heading waits for its counts; while
    pending the browser holds its line unnamed and the terminal prints
    no line. Then the landing line, "main last moved 2 min ago · nothing
    queued": the adopted branch and last main move from `status`, and
    the queue facts from `changes`. The recent rows do not say how long
    ago a branch last moved; a missing status isn't no landing. No lede
    or filter navigation on Work.
  - **Its filters** on the separate Goals and Changes pages keep their
    links and counts; Waits keeps its own filters. Work opens no waits read.
  - **All** has two sections in order, In flight and Landed, each drawn
    only while it has rows. Each draws as soon as its lists and those of
    the sections above it have answered. In flight needs the complete
    live and ended groups as above and the needs and changes watches;
    Landed needs the changes and milestone lists. Refused, ended or
    failed lists count as answered with none; the frame does not hold a
    section. No folded row waits on a read of its own.
    - **In flight · N,** with "what needs attention first, then newest
      started" at the right. **One stable list:** a goal in a live
      milestone never also appears on its own. A part not made keeps its
      last decoded facts (`../forge/parts.md`, 5), so deliveries do not
      fold open lines or displace rows whose facts haven't changed.
    - **Landed, last 24 h · M,** with "Changes" at the right, a link to
      `Changes { project }`. M is the number of pieces in the shared
      Home landing window, not of changes into goal branches (*The
      landing window*, below). With none, do not draw the section.
  - **What goes where:** one pure placement (`work::place`), over the
    lists `work::facts` gathers. The lists' facts, not project settings,
    decide which rows appear.
    - One row per live milestone and per live goal outside a drawn live
      milestone (`Milestones::of`, `milestone.md`, 1). Its nested live
      goals belong under its own row alone.
    - An on-the-way change belongs to the goal its row names, else to
      its chat, else to nothing. It is not its own row where a listed
      live goal or chat holds it. A chat goes in flight while it has
      such a change. Other on-the-way changes and independent changes of
      `attending` have a row each, counting a change in both only once
      (`../forge/records.md`, 9).
    - What needs attention first (`../forge/parts.md`, 5): waits on you,
      held, failed, repairing, then reds owed. Within a fact with a time,
      the oldest need, hold or failure first. Ties and the rest by the
      piece's own task, newest first (jig's `domain/engine/README.md`, 3).
      Activity alone doesn't move a row. Home counts the same pieces.
  - **A line in flight:** a subgrid of one grid for the section, columns
    12 px apart, with the tag column as wide as its widest tag. Each line
    is 14 px on 20 px, with 9 px above and below and a 1 px `--gf-line`
    rule beneath. No card, dot, attention outline, reason, headline,
    byline or change rows. The name has room for a 60-character title
    with the widest state in the 1366 × 745 cut. In column order:
    - **Tag:** goal in the agents' pale blue, change in code's colour,
      chat in the person's; milestone `#f3f0ff` and `#5b34c9`. At night:
      milestone `rgba(167, 139, 250, .17)` and `#cbbdfd`, goal
      `rgba(96, 165, 250, .16)` and `#a9c8ff`, change
      `rgba(148, 163, 184, .16)` and `#cbd5e1`.
    - **Name:** one linked line, ellipsized on overflow, with the whole
      title on hover. A change, goal or milestone opens its Task and a
      chat its Chat. After the name, 8 px apart, the owed mark where
      positive: "1 red", "2 reds", 12 px mono in `--gf-signal`; cut the
      name first, never the mark. Its title is Home's reds line's title
      (`home.md`, 1, *Work*). Owed reds still rank in attention, never
      replace the state.
    - **Bar:** 100 px × 5 px; one segment per goal of a milestone or
      direct task of a goal, 3 px gaps, up to and including eight.
      Done in `--gf-ink`, live in `--gf-goal-running`, waiting milestone
      goals outlined in `--gf-line-2`, and the rest `--gf-line`. Past
      eight, one continuous proportional bar with the same categories.
      Counts come from whole direct summaries, not the opened rows or
      the subtree census. No bar for a change or chat, or for zero units.
    - **Count:** done and total, "10 / 16", muted 12 px mono, right in
      52 px; no count for a change or chat.
    - **State:** the domain's same state as Home's Work tile (`home.md`,
      1, *Work*), its title on hover. At 13 px: needs you, stuck and
      failed `--gf-signal`; landing `--gf-good`; waiting and paused
      `--gf-muted`; moving and repairing `--gf-ink-2`.
  - **Opening a line:** a milestone or goal tag is a button with
    `aria-expanded` false while folded, true while open; a second act
    folds it. Open, a 1 px inset outline in the tag's foreground.
    Multiple may be open, each by its own task, and delivery does not
    fold them. Leaving or changing projects or credentials drops them.
    A change or chat tag is not a button. The opened rows sit below the
    name on the same grid, 13.5 px on 22 px, in `--gf-ink-2`, each title
    a link:
    - a milestone's live goals in join order, prefixed ▸, with its task
      count when nonempty and its Goals state word, muted. No new read;
    - a goal's direct delegates, as the goal page's Tasks lists them
      (`goal.md`, 2), no cancelled ones. ✓ in `--gf-good` for landed or
      done, ▸ running, · waiting, – closed. The count column gives the
      recorded clock if the change landed into this goal's branch. The
      muted state is "landed", "done", "running", "waiting" or "closed".
      Reads start only on opening this goal and close on folding,
      departure or removal (`../forge/parts.md`, 5).
  - **The landing window:** `landed_default` (`../forge/records.md`, 9)
    in the person's current clock hour and the 23 before it, including
    the first hour's boundary and excluding future walls. Select a goal
    at its newest such landing and every independent change once. Sort
    newest first, then lower change task; keep the chosen row's commit,
    names and wall together. Share the selection with Home's Landed
    tile and Latest; redraw at the next local hour even without news.
    - Under the section head, its 24 buckets oldest first across the
      column, 36 px tall, 3 px apart; scale to the busiest bucket,
      minimum 2 px, rounded tops of 2 px, in `--gf-line-2`. Under
      bars 1, 7, 13 and 19 their local hours in two digits and "now" at
      the right, 11 px mono `--gf-faint`.
    - A row 14 px on 20 px, 8 px padding above and below and a rule.
      Time and a `--gf-good` check in a 96 px mono 12 px column, by
      `../view.md`, 6's clock; a linked goal title or change title;
      " in NAME" in muted 13 px for a named milestone, ", now complete"
      only for its last landing at completion in the window
      (`milestone.md`, 2); the short commit at right in faint 12 px
      mono (`../web/public.md`, 3). Show the newest eight, then a
      folded "N more in the last 24 hours" at 13 px with the rest
      underneath. No note counting goal-branch changes.
  - **On a phone** under 760 px, In flight has a tag, a name with its
    mark, a 44 px bar and the state, no count, and 11 px padding above
    and below. An opened line's rows start at the tag's edge. Landed
    retains the chart, times and titles; no milestone or commit.
  - **Who signed** (`../../domain/forge/change/gates.md`, 2, *Sign-offs
    kept at landing*), the shared wording for pages that show sign-offs: a
    landed row's `signed`, from the changes' `landed` or `landed_default`
    row it was made from, named as the engine names them in that row
    (`../forge/records.md`, *A project's changes*, `ChangesSigned`'s
    `name`), as Team names people (`team.md`, 1):
    "you" for the person reading, first, then the others in `signed`'s
    order, each its `name`;
    then, as one more item, the parties with no `name`, the project's
    document not listing them, "one other" or "N others", N in words from two to nine, then
    digits. Two items are joined by " and ", more by ", " with " and "
    before the last: "signed by you", "signed by you and Sam", "signed by
    you, Sam and Kit", "signed by Sam and one other", "signed by two
    others". Work reads no project's people for it. One pure function of the domain's,
    `temper_client_domain::pages::work::signed`, gives the words.
  - **Before an answer and with nothing:** a section claims nothing until its
    lists have answered (`README.md`'s intro; *All*, above). With every list
    answered and nothing listed, All is its head alone, "Nothing in flight
    yet.".
  - **In the terminal** the head and section headings are lines; an
    In flight line reads tag, linked name, reds, count, state as above,
    without a bar or opening. Landed has no chart; its rows are links.
- **Goals** (the greenfield mock's `goals.html`), at `/projects/<project>/goals`,
  in the project's frame, is Work under its Goals filter (1, *Work*):
  Work's head and filters, "Goals" current, take its kicker's place, and
  under them are the project's goals, the filter in its address:
  `GoalsFilter`, All, Needs, Live or Ended, whose query is `?state=needs`,
  `?state=live` or `?state=ended` (`../web/addresses.md`, 1). Choosing one is a move.
  A goal is a tracked agent's task (`goal.md`, 2) at its own `Task` address, so that
  Goals is the list and draws no goal page. Its parts, in order:
  - **Its intro:** under Work's head and filters, the heading, at
    level 2: "5 goals, 3 under way.", the first number
    every row and the second those live and those needing the person; "1 goal,
    1 under way." in the singular; "No goals yet." with none; "More than N
    goals, M under way." only while ended rows remain unread. The heading
    and rows draw once the complete live goals and the ended read, the
    milestones' list and the project's needs watch have answered, so that
    a row's state, its wait's
    words and its milestone's group are whole when first drawn
    (`../../draft/archive/page-round-trips.md`, section 6); before, the
    heading's line is held as Work's is (*Its head*). Then "A goal turns a request
    or a draft into landed work, its own way: W.", W the project's ways in order, lower
    case, joined by ", " (*Ways,* below); with no ways named, "A goal turns a
    request or a draft into landed work."
  - **Its filters:** "All", "Needs you", "Under way", "Ended", the chosen one
    pressed, and no "Start one" (`goal.md`, 3). Under them, the rows, or, once its lists have answered (*Its intro*), "None.";
    "Needs you" is state needs,
    "Under way" running, planning, paused, waits and waits for room, "Ended"
    landed, closed and failed.
  - **"More goals",** a quiet button after the rows while the ended page has
    more, reading the next ended page in its place as "more closed chats"; the
    heading's numbers keep counting the rows read before it.
  - **Its milestones** (`../../draft/milestones.md`, 5.2, *Its filters*): a
    goal in a drawn milestone (`Milestones::of`, `milestone.md`, 1) is drawn
    in its milestone's group, `temper-goals-group`: the milestone's row,
    one link to its `Task`, `temper-goals-row` and `temper-ms-row`, as the
    mockup `../web/home-for-a-person/home.html` draws it: its top line,
    `temper-goals-top`, at the left its tag and its name, its chip's title,
    and at the right, in `temper-goals-progress`, its count, "7 / 8 done ·
    ", and its state's word in its state's token; then its strip; then its
    headline, `temper-goals-line` (`milestone.md`, 2), not drawn under 760
    px; an ended row marked as a goal's is; in the terminal one link,
    "milestone · Store shape · 7 / 8 done · running", then the strip's
    line, then the headline. Then the rows of its goals that the
    filter shows, in the list's order, inset 16 px with a rule at their left
    in the line's colour. The group stands where the first of those rows
    would; a milestone none of whose goals the filter shows is not drawn, and
    a goal whose milestone is not drawn is a row of its own. The intro's and
    the filters' numbers count goals, never milestones. In the terminal the
    milestone's row prints as on Home, its goals' rows under it.

  What it reads: the query `TaskQuery { project, label: the template's,
  tracked, by priority, parts: [GOAL_PART] }`, the label template `shapes::GOAL`'s, its live group
  watched and completed as in *Complete live lists*, and its ended group
  read by when each ended, as `Chats`, and read again only as its mark grows
  (`../forge/parts.md`, 6); `listed` puts goals in the project's index. The rail's facts that the project
  has goals or milestones take this watch and read, and the milestones'
  list's, while the page holds them, with no narrower twin beside them
  (`milestone.md`, 1, *`Domain::has_goals`*). Each row's goal part carries its
  report's headline and when it was written (`goal.md`, 1, *A goal's
  report*; `../forge/parts.md`, 3), with no read per row. The needs are
  the project's needs watch's need rows (`needs-you-state.md`, 1, *The
  project's needs*), never its updates, such as a goal's result to the
  person who started it, each need row's `selection` naming its goals: its document
  as last delivered, with no read, so a need the engine marks reaches the
  page in that watch's next delivery and no delivery of the rail's or the
  goals' asks anything. Until it is delivered the selection is not known;
  a watch refused names none, and one ended keeps the `selection` it last
  delivered, so a goal's "waiting on you" stands through it
  (`README.md`'s opening); a row's headline is its goal part's as last
  decoded (`../forge/parts.md`, 5).

  **A row** is one link to the goal's `Task`, public as `goals::row`, since
  Home's area will reuse it: its top line the chip's title (its spec's first
  line) at the left and at the right, in `temper-goals-progress`, its bar,
  "6 / 9 · " and its state's word; then its
  headline. "6 / 9" is done, then total, of the goal's direct delegates, not
  counting cancelled ones, as its task line counts them (jig's
  `client/domain/contract/documents.md`, 1), true past one page; it is left out, with
  its " · " and its bar, while there are none. An ended row is marked.
  The same row is Home's and this list's (`../../draft/home-for-a-person.md`, 3):
  - *Its bar,* the browser's alone, as the mockup
    `../web/home-for-a-person/home.html` draws it: the goal's page's
    `temper-goal-bar` (`goal.md`, 2), 84 px wide in the row, its parts 4 px
    tall with a 2 px radius, a part a task of the total: the done ones in
    ink (`temper-goal-bar-landed`), then, while the goal is live and done
    is short of total, one in grey (`temper-goal-bar-running`), the rest in
    the line's colour. So "5 / 6 · running" has five in ink and one grey.
    It counts tasks done, whatever they did, so it is approximate, as the
    headline's count is (2, *A goal row's count of landings*); the goal's
    page keeps the exact one. Its name is "5 done of 6"; the terminal draws
    none, the count's words saying it.
  - *Its title,* past 80 characters, is cut at the last space that leaves
    it at most 80 with "…", or at a character's edge where there is none:
    one function of the view's parts, `shared::row_title`, which the
    chats' heading's cut (`chat::short_title`, at 72) shares, and which
    every line, row and card naming a task by its title takes
    (`shared-behaviour.md`, 1, *A task's title on a line*): Work's chat cards,
    nested rows and from lines, and a milestone group's
    rows, as this row.

  **A goal's state** is a pure function, `goals::state`, the first that matches:

  | State | When | Word |
  |---|---|---|
  | needs | live, a needs row's `selection` names the goal | "needs funds" where the goal's own chip is held for `HoldCategory::Exceeded`, else "needs you" |
  | paused | live, held by a placed hold of mode Stop over its own subtree | "paused by you" |
  | waits | live, its chip's phase `ChipPhase::Waiting` listing a dependency, or with `more` | "waits for you" where a dependency is the reader's own need (below); else "waits on NAME" for one, "waits on NAME and NAME" for two whose lines are held, "waits on N tasks" for any other, N its listed dependencies, "N+" with `more` |
  | waits for room | live, its phase `ChipPhase::Waiting` with no dependency listed and `holds` | "waits for its resources"; "waits for room" once a project names a capacity (`../../draft/milestones.md`, section 11), which none does yet |
  | planning | live, no report, no delegates | "planning" |
  | running | any other live | "running" |
  | landed | ended, done | "landed " and its end in the clock form (`../view.md`, 6) |
  | closed | ended, cancelled | "closed" |
  | failed | ended, failed | "failed" |

  A row's **headline** is its report's. With no report: "Planning from the
  draft." planning; "N of M tasks done." running or paused, N and M in
  number words to nine, digits after, its first word capitalised, "Five
  of six tasks done.", "Five of 12 tasks done.", "None of six tasks
  done." for none (`../../draft/home-for-a-person.md`, 3), N its direct
  delegates ended done, whatever they did, since `TaskLine` counts no landings
  (`../README.md`, section 5); "Landed." landed;
  "Closed by you." closed; "Failed." failed; a goal that needs the person
  takes running's words, or planning's with no delegates. A goal that waits
  has no report yet, so its headline is its wait as a sentence, its first
  word capitalised: "Waits on S6.", "Waits on S5 and S6.", "Waits on 3
  tasks.", "Waits for you.", "Waits for its resources."
  (`../../draft/milestones.md`, section 4), on every page that draws its row;
  a report, where one is read, still wins.

  **A wait's names:** NAME is the dependency's id where its title has one
  (*A goal's id*, below), else its title cut at 40 characters by the row's
  cut, from the lines the page holds: the goals' live rows and ended page,
  and, on a page that reads them, its milestones' goals
  (`milestone.md`, 1); "task N" where none holds it, and two not both held
  say "2 tasks". A dependency is the reader's own need where it is the own
  task of a need row of the project's needs watch, the first of that row's `selection`
  goals, the rest being its ancestors (jig's `InboxSelection`): a person
  task addressed to the reader, as a goal asks its person. `goals::state`
  decides a wait from the chip alone, `State::Waits(Wait)`, `Wait`
  carrying the first two listed dependencies, their count and `more`, and
  `State::WaitsForRoom`; the view words them from what the page holds.

  **A goal's id,** `goals::id(title: &[u8]) -> Option<&[u8]>`, one pure
  function of the domain's: its title's leading run of one to three ASCII
  capital letters then one to three ASCII digits, where the title ends
  there or goes on with a character that is neither a letter nor a digit:
  "S7" in "S7 history in task logs", "K10" in "K10 · prepare reconnect
  statements once", "H1" in "H1, Home's parts"; none in "Fix 3 bugs", "s7
  history" or "SS7a". A wait (above), a milestone's strip and its headline
  name a goal by its id where it has one, else by its title
  (`milestone.md`, 2).

  **Ways** are the project's offered ways. A work row's way comes from
  the root's recorded way, never from a template number
  (`../../domain/ways/README.md`, 6). Ended work with no recorded way
  names none (`../../domain/ways/roots.md`, 4).

## 2. Open questions

- **A piece's detail:** the full wait, repair or other reason belongs on a
  piece's page rather than below its line. Such pages can say more later.
- **A goal row's count of landings** (1, *Goals*; `goal.md`, 2): `TaskLine` counts a goal's
  delegates ended done whatever they did, so a row and the goal's headline say "N of
  M tasks done.", and only the goal's own rows, whose chips carry their results, say
  "landed". Default: so; or jig's `Endings` counts change results, a stored and a wire
  field.

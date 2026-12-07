# The TUI's launchpad

The TUI's first screen once signed in, or while it signs in from the
engine's link: the root at `Home { project }` (`../host.md`, 1, *Its
pages*), drawn from `../../../draft/surfaces.md`, 11.1. Its mockup is `../whole-story/launchpad.html`, with
`../whole-story/pair/` and `../whole-story/team/` beside it, whose words
bind and whose figures don't; its parts and their order are the user's
tabs of 2026-12-05 (1). It shares its foot, the
box and the quiet line or a list, with a chat, and its commands are the
TUI's (`README.md`, *The foot* and *The commands*). Its words are said as
`README.md`, *Its words* has them: the view's shared surface,
`temper_client_view::shared`, wherever the browser says the same thing.
Every frame below is illustrative: its words and look are refined on
the recording (`../../../draft/tui.md`, section 5).

## 1. The screen

Illustrative, a person in two projects, Hello and shop, on Hello's,
its Chats tab open, the box holding the focus:

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  127.0.0.1:8367

 Chats 12   Needs you 3   Team 4   Status                          Tab switches
 ────────
 Open
   Away mode                              waiting on you            today 08:12
   csv-export questions                   ✶ Working                 today 07:42
   Why does kache miss on CI?             waiting on you            today 07:10
   Rename the billing tables                                          yesterday
   Ask temper                                                         yesterday
   Draft: monthly totals page                                         Thu 18:40
   Porter's budget                                                    Thu 11:02
   ↓ 5 more  ·  c shows closed

────────────────────────────────────────────────────────────────────────────────
❯ What do you want to do in Hello?  / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Claude Opus 5.5 · high                       3 need you · Tab
```

- **Its parts, in order:** the header (`header.md`); the tab row
  (below); the open tab, one at a time: Chats (4), Needs you (5), Team
  (7), Status (3) or Config (`config.md`); then the notes (7); then the foot (`README.md`,
  *The foot*). The user's request of 2026-12-05, agreed with its mocks:
  the sections stacked on one screen didn't scale, so the body becomes
  one tab at a time, as Codex's agent list and Claude Code's agents
  panel are, and Start goes. Its actions stay in the commands' list:
  `/ask`, `/talk`, and `/sign-in` on a box with a live link
  (`README.md`, 2).
- **The tab row,** the region `tui-tabs` under the header and the blank
  row the header keeps under it (`header.md`), on every tab, which
  stays in view whatever the open tab holds (`../theme.md`, *Its regions*):
  the tabs' names in this order, "Chats", "Needs you", "Team", "Status",
  "Config" (the user's request of 2026-12-05, `config.md`),
  three spaces between two, each but Status and Config with its count after a
  space: Chats' its open chats (4), Needs you's the quiet line's count
  of the project, "3" or "3+" (`rail::count`, 5), Team's its rows
  (7, *Team*); a count is left out at none and until its read answers.
  Then "Tab switches" (`tui-hint`), aligned to the end, left out where
  the row would not hold it two spaces after the names. Under the row,
  a rule `─` under the open tab's name and count, and nothing else. The
  open tab's name, count and rule are `tui-tab-open`, the others'
  `tui-tab`, but Needs you's count, `tui-tab-count` and, while a need
  of the project is overdue by the view's clock (5), `tui-tab-overdue`,
  open or not; in the light theme the two read the same, as its
  palette has them (`../theme.md`, 1). A name is never cut: a window
  narrower than the names wraps the row as skein wraps it.
- **The open tab:** Chats, when a project's launchpad is first drawn,
  at the start and on `/project` (`projects.md`, 1); after that,
  the one the person opened, kept for the run (7, *Coming back*). Tab
  and Shift-Tab change it (`keys.md`, 2). Only the open tab's body is
  drawn, in `tui-sections`, its parts `tui-spaced`, with no blank row
  between the rule and its first line.
- **The window** (the request: "as many rows as the body holds, the
  list scrolling as the focus moves past its edge, with a line saying
  how many more are below"): the rows of Chats, Needs you, Team and
  the Status tab's work stand in a window as many rows high as the body holds,
  the rows the host was told the body has (`Tui::body_rows()`,
  `../host.md`, 1, *The frame*), less every other line the tab draws:
  its blank rows and heads, its "more" lines, the other projects' line,
  the Status tab's paragraphs and the notes, each as they wrap at the window's
  width; at least one row. While rows lie above the window, its first
  line is "↑ N more"; while rows lie below it, its last is "↓ N more",
  N how many (`tui-hint`), each two columns in, as a row's words. The
  window moves only when the row picked would leave it, and by as
  little as keeps it in view: the pick moving down past its last row
  makes that row the last shown, up past its first the first. A row
  coming or going keeps the window's first row where it can. With
  nothing picked it starts at the top; before the first frame, the
  body's rows 0, it holds every row.
- **Their rows:** each an unnumbered item of a list under `tui-rows`,
  whose mark is a space, so that its words stand two columns in, and
  the row picked `tui-picked` (7, *The list*), its title and time in
  the picked paint, its state and a need's mark keeping their own. Its
  columns are aligned down the tab: its last one, a time or when it
  asked, at the row's end; before it a state's column, where the tab
  has one, as wide as the widest state of the tab's rows; the title
  or words first, cut at a word with "…" where they would pass their
  column; two spaces at least between two columns. No row draws its
  place among the tab's rows, and no command takes one (the user's
  word of 2026-11-27): the list's keys reach them and Enter opens one
  (`keys.md`).
- **Before a project:** before `me`, "Connecting to PLACE", PLACE as
  the header's second line names it (`header.md`), the state
  "Connecting"; *out of date,* in front of a box: the view's "This
  temper is out of date: run the temper the engine runs.", the state
  "Out of date"; out of front, the screen of a build refused stands in
  the launchpad's place (`refused.md`); with no project, 7, *No project
  yet*. Each stands under the header, with no tab row. *A sign-in not
  kept,* when the credential's write failed: the line "This sign-in
  could not be kept: the next temper asks for a link again."
  (`tui-refused`), the open tab's first line, or alone with no project.
- **Where it departs from its mockups,** each for a reason: it is one
  project's, the root's, where the mockups and
  `../../../draft/surfaces.md`, 11.1 hold the brief, Where you left off
  and Needs you across the person's projects: the user's word of
  2026-12-02, "what about limiting the launchpad to 1 project? we could
  have a /project command and save the last visited project", after
  every row named the same project (2); so the headline and the brief
  are the project's Home's (3), no row names a project (4 and 5), other
  projects' needs are one line under Needs you (5), `/project` goes to
  another (`projects.md`, 1), and the TUI opens on the project last
  visited (`../host.md`, 1, *Its pages*); the header is two lines,
  the mark, the build and the place, and names no project (`header.md`),
  where the mockups frame the project and the deployment, the
  project named on the quiet line: the user's request `tui-14` of
  2026-11-15; the sections are tabs (above), Where you left off is
  Chats, chats alone, and the headline and the brief are the Status tab's, read
  when it opens (the user's request of 2026-12-05); a need's row says
  when it asked, "asked 20 min ago", and not who, since no read names
  the asker (8); the quiet line names the link's state, "● Live", as
  the Pair mockup does, first, at the row's start, where the mockup has
  it after the model: the user's request `tui-21` of 2026-11-15 has it
  in one place on every screen (`README.md`, *The link's state*);
  "Landed this week" (Pair's) is not drawn, not being in
  `../../../draft/surfaces.md`, 11.1; Team's columns are its rows'
  names, the areas each holds and its line, where the mockup words an
  area as a phrase ("tests and proof"), since an area's name is a
  label's (`../../../domain/areas.md`, 2); and Chats lists no talk with
  a role, which no read lists (4).

## 2. Its reads, the root project's

- **Its project:** the root's, `Home { project }`, the one the TUI
  opens on (`../host.md`, 1, *Its pages*) or `/project` goes to (`projects.md`,
  1). Every tab, the box and the quiet line are
  that project's alone (1, *Where it departs from its mockups*): the
  box's words start a chat in its own copy of it, with Home's composer's
  words and picker (`copy.md`, 1), and `/ask` asks Ask temper in it.
  Other projects reach it as one line under Needs you (5) and as
  `/project`'s list.
- **Asked by the TUI alone:** the domain's
  `boundary::Event::Launchpad`, which the TUI's host gives the root
  once, right after `LookKept` follows `Start` (`../host.md`, 1, *The
  look*). The domain keeps it for the root's life. No other shell gives
  it, so the browser's Home, and `temper-box open`'s, are unmoved.
- **Home, with it given,** reads what the browser's Home reads, as it
  reads them (`../../pages/home.md`, 1): the project's needs watch and
  the forge's approvals, its decided documents, which a walked need's
  reason reads (`../../pages/needs-you.md`, 1, *Why it reached you*),
  its composer and picker, and its chats, which start Ask temper's chat
  and give To begin and Chats theirs: their live list, whole
  (`Chats::live`, which reads on past its watch's window while it says
  more lie past it), and their first page of closed chats
  (`Chats::closed_rows`, read again as a chat of the list ends); but
  not the browser's lists of the project's goals, milestones and
  changes, which it draws nothing from, and not the project's status,
  which is the Status tab's (below); so its facts (`pages::home::facts`) count
  the project's needs, and the needs (`pages().needs().needs(inbox,
  approvals)`) and `shared::need_prompts` hold the project's alone, in
  Needs you's order. Beside them:
  - *the Status tab's reads,* `pages::launchpad::StatusTab`, opened the first time
    the Status tab shows on the project's launchpad, never before (3,
    *Read on demand*): Home's watch of the project's status, its facts'
    `status` and `Looked`, as the browser's Home watches it; and the tab's
    own copies of the reads Work's In flight places pieces by
    (`../../pages/work.md`, 1, *Its reads*): the project's live work
    roots with their `WorkPart`s, read on past the watch's window as
    Work reads them (*Complete live lists*), the project's ways in offer
    order and its `changes`, the needs being Home's own. The roots' query
    names no requester: a piece started by an offer the person accepted
    in a chat is the chat's request (`../../../domain/copies/offers.md`,
    3.2), so the person's own are picked from the project's (3, *Your
    work in flight*). The same opening reads the project's first ended
    work page. Later pages and the work-roots mark work as on the web
    (`../../pages/work.md`, 1, *The Work page*).
  - *the team's reads,* for Team (7): Team's roles' watch and
    the project's document, which every project page reads
    (`../../pages/team.md`, 1, *Its reads*); each listed role's Now, read
    as Team reads them, which Team alone read before; and the project's
    findings document, for its areas and triager (`../../pages/talk.md`,
    3).
  - *the other projects' statuses,* only while the TUI's list of
    projects stands (`projects.md`, 1, *Its reads*).
  - *the person's dial,* for Config's Your dial row (`config.md`, 3):
    the `dial` document, one watch in the person's own scope holding
    every project's row, opened the first time the Config tab shows, as
    Brief's are on Brief's, and kept as they are. Nothing at the start
    waits on it (*Drawn together at the start*, below).

  Leaving Home leaves none of the launchpad's own (*Read once, then kept
  by watches*, below).
- **Read once, then kept by watches** (the user's word of 2026-12-04,
  agreed on 2026-12-05): the launchpad's state is the TUI's for its run,
  not Home's page's, so that coming back from a chat draws it at once,
  with no "Reading" and nothing moving in, and changing tabs is as
  instant.
  - *Opened* as Home is entered with the launchpad given: at the start,
    and on `/project` (`projects.md`, 1), as above; the Status tab's, the
    first time it shows.
  - *Kept:* leaving Home for another page, a chat, a talk or the
    `NewChat` a place not yet started passes through (`README.md`, 2,
    *Not yet started*), leaves none of the launchpad's reads. They stay
    open by their watches, and each notification of one is taken while
    that page stands as Home takes it: a delivery or an ending, and what
    it opens in turn opened then, a listed need's asking task among
    them. So the launchpad's state is current when it is drawn again,
    never caught up then.
  - *Coming back,* the root's return to `Home { project }` of the same
    project opens none of them again and sends no read for them: Home
    stands as kept, with what was notified while away;
    `answered(root, project)` holds at once where it held when the person
    left; and the TUI draws it in that report's frame (7, *Coming back*).
  - *Which:* the reads the launchpad draws or waits on: the start's
    reads (*Drawn together at the start*, below), the decided documents
    a walked need's reason reads, Home's chats, which To begin, Ask
    temper and Chats draw on, and the Status tab's once opened. The
    browser Home's lists of the project's goals, milestones and
    changes, which the launchpad draws nothing from, it never opens
    (above), so they take none of a chat's room.
  - *Until:* they are left as the root goes to another project's Home,
    whose own open as at the start, the Status tab's only once it shows
    there, or back to the start's address (`../host.md`, 1, *Its
    pages*). The other projects' statuses stand only while the list of
    projects does (above).
  - *The look,* the Status tab's alone (3, *The look*): coming back is the
    launchpad shown again, not Home entered again
    (`../../pages/home.md`, 1.1, *The look*), so the sitting kept
    stands and neither the headline nor the brief moves on return.
  - *Their room* (the user's word of 2026-12-05): the terminal's client
    holds 48 watches and 50 handles, 17 more than the browser's 31 and
    33, and the engine's room per stream is 48 to match
    (`../../../protocol/configuration/limits-client.md`, 1). The 17 are
    the launchpad's, the domain's `Limits::launchpad`: its kept reads hold
    them beside the page that stands, so that a chat keeps the room it
    had when Home's reads were left: the tasks it delegated followed live
    are at most the client's watches less the 7 it keeps for `me`, the
    accounts, the chat's own and its run's, and less the launchpad's 17:
    24, as before and as in the browser (`delegation::bound`). The kept
    reads hold about eight watches before the Status tab opens (the
    needs watch, Home's chats', the roles' watch, the project's document,
    decided, findings) and four more once it has (the project's status,
    and the work roots, ways and changes of the tab's work), and one more
    once Config has shown (the person's dial); a role's Now and a
    cursor read of the roots past their window are reads, each handle
    given back at its answer, so they take none. The rest of the 17 is for the
    later reads that join them. A launchpad that would keep more than 17
    is the user's to size, never a chat's room taken. The chats read
    ahead (below) take none of it: they hold no watch, only one read at
    a time.
  - *Seen from the pages:* while another page stands, the root's page
    surface answers for that page as before: `Pages::home()` and
    `Pages::launchpad_status_tab()` are `None`, and what a chat or a talk
    holds of its own, its inbox and its chats among them, is its own, so
    that no read or word of a chat's is the launchpad's, nor the other
    way.
  - *The browser unmoved:* no other shell gives `Event::Launchpad`, so a
    browser's Home leaves its reads on leaving, as every page does, and
    reads its status as it is entered.
- **Chats read ahead** (`kept-chats.md`, 2): once the start's reads
  have answered, and while the launchpad stands, the root reads the
  first five open chats of Chats into its kept chats. It makes one read
  at a time, and only while no other read is out, so that a chat opened
  next draws at once.
- **Other projects' needs** are counted as the rail counts a project's:
  for each of `me`'s projects, `rail::count(root, project)`
  (`../../pages/needs-you-state.md`, 1, *The rail's count*), the count a
  chat's quiet line gives its project, which for a project no page of it
  shows is the session's own needs watch's, unfiltered, which every page
  holds for the rail's count. They give Needs you's last line (5)
  and the list's needs (`projects.md`, 1). Home keeps no unfiltered
  inbox of its own: one window of every project's cards would let
  another project's crowd the root's out of Needs you's rows.
- **No reads across, the why:** the brief and the headline are the
  project's Home's (3), from Home's own status and `Looked`, so Home on
  All projects' statuses go; and Needs you is the project's (5), so the
  unfiltered inbox and the four projects' decided and findings
  documents go with it. A look at another project is its own launchpad,
  never the list's.
- **What crosses to the TUI,** the domain's public surface:
  `boundary::Event::Launchpad`, a variant with no fields;
  `boundary::Event::Projects { open: bool }`, the TUI's list of
  projects standing or gone (`projects.md`, 1);
  `boundary::Event::StatusTab { shown: bool }`, the Status tab shown on the
  launchpad or no longer (3, *Read on demand*);
  `Pages::launchpad_status_tab(&self) -> Option<&launchpad::StatusTab>`,
  `Some` on a Home that holds the Status tab's reads; `pages::launchpad::work(root:
  &dyn Root, project: u32) -> Option<List<work::Piece>>`, the person's
  own pieces in flight in Work's In flight order (3, *Your work in
  flight*), `None` until the Status tab's reads have answered as
  `work::flight` waits on Work's, each `Piece` as `work::flight` gives
  it; `StatusTab::line(&self, client: &Client, task: u64) ->
  Option<&c::TaskLine>`, a listed piece's live task line, for its state,
  counts and activity; `pages::launchpad::history(root: &dyn Root,
  project: u32) -> Option<work::History>`, the same ended-work projection
  as the web; `Act::MoreEndedWork { project }` asks for the next page
  from the visible Status tab; and `StatusTab::too_large(&self, client: &Client) ->
  Option<jig_client::TooLarge>`, the first of its roots', ways' and
  changes' refusals; `Pages::chats()`'s `Chats::live`,
  `Chats::closed_rows` and `Chats::more_closed`, as the web's Chats
  reads them;
  `pages::launchpad::answered(root: &dyn Root, project: u32) -> bool`,
  for the start's wait (*Drawn together at the start*, below);
  `pages::launchpad::activity(root: &dyn Root, project: u32) ->
  Option<Option<Wall>>`, another project's last activity as its status
  read for the list says it: `None` until that status is delivered,
  `Some(None)` where it holds neither `last_landed` nor `last_main`
  (`../../forge/records.md`, 11), else the later of the two;
  `pages::home::facts(root, project, wall)`, its `brief()` and its
  `status`, as the browser's Home reads them; `rail::count`, for the
  quiet line's count, Needs you's and other projects' needs; and for
  Team (7), `team::shown_at(root, project, wall)`'s `roles`, each with
  its Now, and its reader's `Person` with what waits on them, and
  `team::areas(root, project)`.
- **The view's words,** in `temper_client_view::shared`, which the
  browser's Home calls too, so that the two say them alike:
  `shared::home_headline(w: &Words, name: &[u8], facts: &home::Facts,
  now: Wall) -> (Box<[u8]>, Option<Wall>)`, Home on any project's
  headline, its landed sentence then its needs sentence
  (`../../pages/home.md`, 1, *Home on any project*, *the headline*), with
  the instant its words next change. The brief's sentence and its
  `lede` are the TUI's to lay out (3), where the web's lede joins them.
- **A need's prompt** (`shared::NeedPrompt`) carries, beside its object,
  project, mark, line and act: `since: Option<Wall>`, when the need began
  waiting, a card's wait as the inbox's page says it and an `approvals`
  row's `since`; and `why: Option<Box<[u8]>>`, its reason line,
  `shared::why` of its need, `None` where that gives none.
- **Each drawn at the next frame after it changes,** once the start's
  wait has ended (below); the TUI derives none of them again.
- **Drawn together at the start** (the user's word of 2026-12-01, "the
  layout changes while loading"): until the start's reads have
  answered, at most 3 s from the link first going Live (`Link::Live`),
  the launchpad draws the header and under it one line,
  "Reading PROJECT…" (`tui-hint`), PROJECT the root's project's name in
  `me`, and no tab row; then the tab row and the open tab are drawn
  together, so that none moves another as it comes.
  - *The start's reads:* Chats' chats, their live list's first window
    (`Chats::live`), not the closed page, which waits for `c`; Needs you's needs, the project's
    needs watch and the forge's approvals, with the task each listed
    need's asking names, whose title its line says (`shared::need_line`);
    Team's roles' watch, the project's document, each listed
    role's Now and the project's findings document (7); and the
    project's ways (`forge().ways`). Not the Status tab's, which wait for
    it (3). A
    read answers as `../../pages/README.md`, 4 has it, whole and with its
    value, an empty value counting; one that ends without its value is
    no answer, and the wait runs to its bound; a read the domain does not
    ask, the task of a need that names none, is none to wait for, and
    neither is the session's count of other projects' needs, whose line
    comes as it answers.
  - *The domain says it:* `pages::launchpad::answered(root, project)`,
    true once each of the start's reads for that project has answered,
    so that the TUI reads no read's internals; it reads no clock.
  - *The wait,* `Tui`'s: the wall instant the link first went Live in
    the run, and whether the wait has ended. It ends once, at the first
    frame where `answered` holds or the wall has reached that instant
    and 3 s, the instant the frame's `tick` asks for; it never begins
    again in the run. After it each part is drawn as its read answers,
    as above: a read answering past the bound takes its place then; the
    launchpad come back to draws at once from what is kept (*Read once,
    then kept by watches*), and another project's, gone to by
    `/project`, as its reads answer.
  - *A tab still reading* (the user's finding of 2026-12-06: "the
    screen seems empty and stuck"): after the wait, a tab whose part of
    the start's reads has not answered says so in its body, one line,
    "Reading chats…", "Reading what needs you…" or "Reading the team…",
    with its time from a second on (`loading.md`, 2).
  - *Around it:* before `me`, "Connecting to PLACE" stands (1, *Before
    a project*); with no project nothing is waited for (7, *No project
    yet*), nor out of date. The sign-in not kept and the notes stand as
    ever; the playground's banner stands in the Status tab (3). Rows not drawn
    are none of the list (7, *The list*), and the commands are offered
    as their reads say. The line claims nothing empty
    (`../../pages/README.md`, 4).

## 3. Status

The fourth tab (the user's request of 2026-12-05: "read on demand
… as a small version of the web's Home"), named Status since it holds
more than the brief (the user's word of 2026-12-06): the project's
headline, its brief whole, the person's work in flight and the project's
ended work. Illustrative, at 80 columns:

```
 Chats 12   Needs you 3   Team 4   Status                          Tab switches
                                   ──────
 Three pieces of work landed since you last looked. Three things need you.

  • CSV export is in review, its last two changes queued to land.
  • Porter is held on its budget, and the kache change broke two of the suites
    that Prover is repairing.
                                           Written by the status agent at 07:42

 Your work in flight
   goal       Porter's budget       held: budget            0 of 2    yesterday
   milestone  Monthly totals and…   waiting on 2 delegates  1 of 3  today 07:50
   goal       csv-export            ✶ Working               2 of 3  today 07:42

 Ended
   change     Index ended work                              26 min  ✓ landed
   milestone  Store shape                                      3 h  ✓ done
   Show more
```

- **Read on demand:** nothing of it is read until its tab first shows
  on the project's launchpad. The host gives the root
  `boundary::Event::StatusTab { shown: true }` in the report after which
  the Status tab first stands on the screen, and `shown: false` in the
  one after which it no longer does, another tab, another page or the
  launchpad left among them (`../host.md`, 1, *The launchpad's reads*).
  The root opens the tab's reads (2) at the first `shown: true` on the
  project's launchpad and keeps them from then; the browser, which
  gives none, reads Home's status as ever.
- **While it reads:** until the project's status has answered
  (`../../pages/README.md`, 4: delivered, too large, or none to ask for
  a project To begin), a blank row and "Reading PROJECT's brief…"
  (`tui-hint`), alone; then its parts together, so that none above the
  work moves. Each is drawn as its read answers after that.
- **The headline:** Home's landed sentence and its needs sentence, as
  the browser's Home on the project says them
  (`shared::home_headline`, 2, *The view's words*), "4 pieces of work
  landed since you last looked. One thing needs you.", one paragraph,
  bold (`tui-headline`), never the brief's sentence, the headline being
  code's.
- **The brief whole,** as the web's Home draws its brief
  (`../../pages/home.md`, 1.1, *The brief*), the user's request of
  2026-12-05: the project's latest brief, new to the person or not
  (its status's `brief`, where `home::Facts::brief()` holds only a new
  one), a blank row under the headline, then its points, every one in
  order, each a bullet (`tui-points`): a "•" in the dim colour one
  column in from the headline's first, a space, then the point's words,
  wrapping under its own words and never cut, where the web draws at
  most four, each cut to its line; then the byline in the web's words,
  `HomeByline`'s "Written by the status agent at HH:MM" (`tui-byline`,
  aligned to the end), HH:MM the brief's `at` in the view's clock
  (`../../view.md`, 6, *clock*). With no brief, none of them; refused
  as too large, the refusal's line in their place.
- **Your work in flight** (the same request, after a milestone of the
  user's was missing from "Your goals"): the head "Your work in flight"
  (`tui-head`) and under it `pages::launchpad::work` (2), the person's
  own pieces of work in the project that have not ended: the pieces
  Work's In flight lists (`../../pages/work.md`, 1, *What goes where*:
  a task naming its way in `recipes` that is its own work, a milestone
  one row with its goals inside it, a chat none), those whose requester
  is the person or whose `WorkPart` holds a `source_chat`, which it
  holds only for whoever accepted the offer that started it in their
  chat (`../../forge/parts.md`, 3); in In flight's order, what needs
  attention first (waits on you, held, failed, repairing, then reds
  owed), then newest started; in the window (1). Each row, its columns
  aligned down the list (1, *Their rows*): the way's tag, its
  `recipes.name` ("milestone", "goal", "change", "land"), in a column
  as wide as the widest tag, painted by the way's place in the
  project's offer, `tui-way-1` to `tui-way-6` (`../theme.md`, 1, *The
  ways' colours*), past six or no longer offered `tui-hint`; its
  title, cut at a word with "…"; its state, as a chat's (4), the view's
  `shared::chat_state` of its line (`StatusTab::line`) painted by its kind;
  "N of M" (`tui-hint`), its `delegates_done` and `delegates_total`,
  where it has direct tasks; and its last activity, dated, at the row's
  end. Enter, Right or `o` on one opens its page on the web
  (`/tasks/T`), as `/web` does (7, *The list*). Left out with none and
  until its reads answer; refused as too large, the refusal's line under
  the head.
- **Ended** is the project's history below Your work in flight, not a
  personal filter on it. It draws the web list's order and facts
  (`../../pages/work.md`, 1, *The Work page*): way, title, short age
  since it ended and marked outcome. Use the same way colours as the
  live list, leaving the tag blank when unnamed. Full titles open the
  task page through the usual row keys; summary-only rows have no
  opener. The rows share Status's window. With a continuation, even on
  an empty cut page, the last selectable row is "Show more", with
  Enter or Right asking for the next page (`keys.md`, 3). The composer
  keeps its keys. Leave out the section with neither rows nor a cursor.
- **The look** (`../../pages/home.md`, 1.1, *The look*): the
  launchpad's looks go only while the Status tab shows, since only it shows
  what a look says was seen: the first once the status is delivered
  after the tab's reads open, the entry look, whose sitting the headline
  counts from; then one every 10 minutes while it shows; none while
  another tab shows or the launchpad is left; one at once as it shows
  again, as Home shown again after being hidden. So "since you last
  looked" counts from the person's last sight of the Status tab, or of the web's
  Home.
- **In front of a box,** the playground's project has no brief and no
  headline: its banner stands in their place (`../box.md`), and the work
  lists under it.
- **Reaching it:** Tab, or `4` from the list (`keys.md`, 2); no
  command opens it, `/brief` gone (`README.md`, 2, *Offered*).

## 4. Chats

The first tab, opened first: the person's interactive chats in the
root's project, the user's request of 2026-12-05, "lists interactive
chats only … no goals and no other work items": Home's chats' live
list (`Chats::live`, 2), the person's chats, Ask temper's and design
sessions on the record, which carry the chat template's label
(`design-session.md`, 1), those that have not ended and never one this
run closed by `/close`, left out from the frame the TUI goes back to
the launchpad on, before its read ends (`chat.md`, section 1,
*Closing*); all of them, newest activity first, the lower task first
between two of one time, in the window (1).

- *The head "Open"* (`tui-head`, as "Closed" is), the user's request
  of 2026-12-05: the tab's first line, over the open chats' rows,
  whether the closed chats show or not, so that `c` moves no row; it
  scrolls with the rows, in the one window, as "Closed" does. "Open"
  pairs with "Closed" and "No open chats"; the web's Chats filter's
  word, "Live", is not used, the quiet line's "● Live" saying it of the
  link.
- *Each row:* its title, jig's one title cut as every row cuts one
  (`../../pages/shared-behaviour.md`, 1, *A task's title on a line*); its state as
  Home's Chats row words it (`shared::chat_state`), in the state's
  column, but for a chat whose wait is its delegates the chat's waiting
  row in brief, "waiting on a goal", "waiting on a delegate" or
  "waiting on 3" (`waiting.md`, 3, *A row's state*); and its last activity at the row's end, in the view's *dated*
  form (`../../view.md`, 6: "today 08:12" today, "Thu 18:40" in the
  week, the date before; `tui-hint`). Both follow the chat's run and
  delegates, the launchpad standing or kept, since the row is what the
  person picks a chat by (`../../pages/chats.md`, 1, *Following its chat*).
- *A state's paint,* by what it says: waiting on the person, "waiting
  on you", `tui-chat-waiting`; at work, the chat's run under way,
  "Working" or the run's other words the view gives while it goes,
  `tui-chat-working`, after a frame of the working row's moving mark
  and a space, the same frames at the same pace (`working-row.md`, 1, *Its
  mark moves*), the launchpad ticking for it while such a row is
  drawn; any other, `tui-chat-idle`.
- *Its last line,* in the window's (1): "↓ N more" where rows lie
  below, then, after "  ·  ", "c shows closed" (`tui-hint`), or that key
  alone where none lie below: "↓ 4 more  ·  c shows closed".
- *No open chat:* once the list has answered with none, the line "No
  open chats" in the rows' place, under the head, then the key after
  "  ·  ".
- *The closed chats,* shown and hidden again by `c` in the list
  (`keys.md`, 3): after the open ones, a blank row, the head "Closed"
  (`tui-head`), then the closed chats Home's chats read
  (`Chats::closed_rows`, the closed read's first page, newest ended
  first), each a row as an open one's but with no state, its whole row
  `tui-chat-closed`; the last line then "↓ N more" where rows lie below,
  "↓ N more closed" where all of them are closed, and "c hides them".
  The open and the closed rows are one list in one window, so the heads
  scroll with them. Older closed chats, past the read's first page,
  are the web's Chats page's (8).
- *Opening one:* Enter or Right on an open chat's row opens it,
  `Act::Go` to its `Chat { task }`, followed as `../host.md`, 1 says;
  on a closed chat's, the same, which draws the chat closed, its box
  saying so and taking no words (`chat.md`, 1, *Closing*).

Not listed: the person's work in flight, the Status tab's (3);
and a talk with a role (`../../../draft/surfaces.md`, 11.1 and 11.3):
no read lists the talks a person has open (`../../pages/talk.md`, 4),
and `/talk NAME` opens a role, and its open talk with it (`README.md`,
2, *`/talk`*).

## 5. Needs you

The second tab: every need of the root's project, in Needs you's order
(`Session::needs`, the inbox's cards then the forge's approvals and
follows' asks, those marked later last), in the window (1), each as the
view's `shared::need_prompts` reads it:

- *its mark,* by its kind (the user's request of 2026-12-05): "?" for a
  question (`tui-need-question`), "$" for money, a task held on its
  budget (`tui-need-money`), "✓" for a sign-off, a change waiting for
  the person's review on the forge (`tui-need-sign-off`), and "•" for
  any other kind, a proposal, another hold, a person's task
  (`tui-need-other`). A kind the engine adds later takes its mark then
  (`../../../draft/surfaces.md`, 11.1);
- *no project,* as Chats' rows (4);
- *its words* as Home's lines say them, "TITLE: SHORT"
  (`shared::need_line`), cut before the row's end column;
- *when it asked,* at the row's end, "asked AGO" (`tui-hint`), AGO its
  `since` in the view's *ago* form (`../../view.md`, 6): "asked 20 min
  ago", "asked just now", "asked at 08:12", "asked yesterday", "asked
  Tue"; left out with no `since`;
- *overdue,* " · overdue" after it (`tui-signal`), where the need's
  bound is *overdue* and has passed by the view's clock: a card's
  inbox row's bound, a sign-off's approval row's `bound`, a follow's
  owner row's `bound` (`../../forge/records.md`, 12; `../../forge/README.md`,
  4.2, its mark "•"), every kind of need alike, as Needs
  you's page marks them (`../../pages/needs-you.md`, 1.2; the user's
  answer, 2026-11-30). The tab's count is then `tui-tab-overdue` (1),
  from the frame at which the first passes its bound.

A row says no reason: its reason is the walk's (6), which Enter on it
starts.

- *Other projects' needs* (the user's word of 2026-12-02): while
  another of `me`'s projects has open needs, by the rail's count of
  it (2, *Other projects' needs*), the tab ends, after a blank row, with
  one line, no row of the list (7, *The list*), its mark a space as the
  rows': "Also N in P · /project P" (`tui-hint`), N that
  project's count as the quiet line says one, "2" or "3+", and P its
  name in `me`; where two projects or more have them, "Also N in M
  projects · /project", N their counts together, "+" after it where
  one is cut, and M how many they are, since the list says each's.
  With no need of the root's project, "N in P · /project P" or "N in
  M projects · /project", no "Also" before nothing. It is cut at the
  row's end with "…", as a row's words are.
- *No need:* once the needs have answered with no row to show, Home's
  needs sentence (`needs_sentence`) in the rows' place, its number and
  "+" the quiet line's count's.
- *The quiet line's count* is the root's project's, the rail's
  (`rail::count`), as on a chat (`README.md`, 1, *The quiet line*),
  and so are the tab's and the sentence's: other projects' needs are
  this line's alone.

## 6. Walking what needs you

Enter on a need's row of Needs you (5; `keys.md`, 3), no command
starting it since `/needs` went (`README.md`, 2, *Offered*),
which shows that need first: a prompt a need, under the box in the quiet line's
place (`tui-list`, an options menu after the box, its head a line of
its own, `tui-list-head`), one after another in Needs you's order
(`../../../draft/tui.md`, section 3, *Needs from elsewhere*), the root
project's, as Needs you's rows are; another project's are walked from
its own launchpad (5, *Other projects' needs*):

- *its reason,* under the head, a line of its own (`tui-why`): the
  prompt's `why`, "Reached you because it is an implementation choice,
  which asks you unless your dial is hands-off." (`../../pages/needs-you.md`, 1, *Why it
  reached you*); left out where it has none, and drawn once its
  project's decided document answers;
- *a question* the person may answer: as the chat's question
  (`chat.md`, 2, *The chat's question*), its question line the head, its
  choices numbered, the recommended one first and active, "Tell it
  something else", then "Next";
- *a sign-off:* its row's words the head; "1. Review on FORGE ↗", the
  browser's words, which opens the forge's review page through the
  opener (`shared::need_prompts`' `Review`, the page the browser's card
  links), then "2. Next";
- *money and any other kind:* its row's words the head; "1. Open it on
  the web", which opens Needs you for the need's project on the web
  (`/<project>/needs`, `address::print`; `../../web/addresses.md`, 1)
  through the opener, then "2. Next".

A choice taken, or "Next", shows the next need the walk has not shown;
with none left the walk ends and the TUI notes "Nothing else needs you."
(`tui-note`) until the next send or screen. Esc ends the walk. "Tell it
something else" sets the question aside: the box's next words answer it,
as a chat's question's words do, and the walk goes on after the send.
Words typed while a prompt stands end the walk, the box keeping them.
`n` types in the box on every screen, the user's word of 2026-11-27,
and starts a new chat from a chat's row of the list (`keys.md`, 3):
no bare letter starts the walk. On a chat a chat's question is its own.

## 7. Its other parts

- **No project yet:** while `me` names no project the root stays at its
  start's address (`../host.md`, 1): the border holds "temper" alone, and
  under it the view's "No project yet" and the TUI's "Setting temper up
  makes your first project: open ORIGIN in a browser.", ORIGIN the
  origin printed, `http://HOST:PORT` or `https://NAME` (`../README.md`, 1). The
  box takes commands alone, its placeholder "/ for commands", and Enter
  on other words sends nothing: Ask temper's chat is a project's, by its
  template (`../../../draft/ask-temper.md`, section 9), so with no project
  there is no one to ask. In front of a box the welcome stands in its
  place (`../box.md`).
- **Team** (`../../../draft/surfaces.md`, 11.1: "each role, its area
  and its Now in a line"), the third tab: a row each, in the window
  (1):
  - *its rows,* the project's live standing roles in Team's order
    (`team::shown_at`'s `roles`, `../../pages/team.md`, 1, *Standing
    roles*), all of them, then, while the person holds an area of the
    project, theirs, last;
  - *its name:* a role's name (`tui-name`), or "You" on the person's,
    padded with spaces to the longest of the tab's names and three
    more;
  - *its areas:* the names of the areas it holds (`team::areas`;
    `../../pages/talk.md`, 3), in the areas' order, joined by ", ", then
    "triage" where it is the project's triager (`tui-hint`), padded to the
    longest of the tab's and three more; a column left out where no
    row holds one;
  - *its line* (`tui-hint`): a role's, its Now's first line, as Team's row
    reads it; the person's, what waits on them in the project, as Team's
    person line says it, "Two questions wait on you." (the view's
    `shared::person_line`, `../../pages/team.md`, 1, *A person's line*);
    none while unread.

  The row's words are cut at a word with "…" at the row's end. With no
  row, once the roles' watch has answered, the line "No role works in
  PROJECT yet." in the rows' place. Enter on a role's row talks with
  it (`keys.md`, 3).
- **The list** (the user's word of 2026-11-27: the launchpad's rows are
  a list above the box): the open tab's rows, Chats' (its open chats,
  then its closed ones while shown), Needs you's, Team's (a role's row:
  the person's "You" acts on nothing and is none of it) or the Status
  tab's pieces; the heads, the headline, the brief, the lines "↑ N more" and
  "↓ N more", the other projects' line and the notes are none of it. It
  and the box are the focus's two places, and the keys that move the focus between
  them, the list's single keys and a row's, renaming a chat on its row,
  the quiet line's keys and the keys screen are `keys.md`'s (the user's
  request of 2026-12-04, agreed on 2026-12-05). Chats holds every live
  chat of the project (4); what needs the person is walked,
  answered in its chat or on the web.
  - *Drawn:* the row with the focus carries `tui-picked`: the focus's
    mark `❯` in its list mark's place, a need's own mark kept after it,
    its title and time in the accent, across the band (`../theme.md`, 2,
    *The band*), its state and a need's mark in their own
    paints. The box keeps its words, never cleared, drawn
    without the focus: no caret, its words dim (`tui-hint`). The quiet
    line's right half says the row's keys (`keys.md`, 5), the tab row
    saying Tab's.
  - *Back from a chat* (the user's word of 2026-12-02): Left at a
    chat's box's start (`README.md`, 1, *← at its
    start*) comes to the launchpad wanting that chat's row in Chats
    (4), which opens. The first frame that draws Chats picks it, the
    first frame back, its reads being kept (2, *Read once, then
    kept by watches*), the list holding the focus as when a key puts it
    there (`keys.md`, 1),
    so that Enter goes straight back; the box keeps its words, dim. With
    no row for it there, the focus is in the box, as from `/new`. A key
    given before that frame, or leaving the launchpad, drops the want,
    so the focus never moves from where the person last saw it.
  - *Coming back* (the user's word of 2026-12-04, agreed on
    2026-12-05): the launchpad comes back as the person left it, drawn
    from the kept reads in the first frame back (2), on the tab they
    left, the closed chats shown or not as they left them, the row they
    left picked and the window where it stood. Leaving keeps the row
    picked and whether the list holds the focus: Enter or Right on a
    chat's or a role's row, which goes to its chat or talk, keeps that
    row picked, the list holding the focus; any other way out keeps the
    pick as it stood, none where the focus was in the box. Coming back
    from a chat, a talk or a place not yet started, the first frame
    draws that row picked, the focus where it was, and the box its
    words (`README.md`, 1, *Its words kept*); but Left from a chat
    wants that chat's row (*Back from a chat*), and `/new` comes back
    with the focus in the box and nothing picked, a new chat being its
    errand. A row no longer drawn, a chat ended or closed elsewhere
    while away or a need answered, is not picked: the focus is in the
    box. Another project's launchpad, by `/project`, starts on Chats,
    the closed chats hidden, nothing picked.
  - *Its state,* `Tui`'s, kept for the run across leaving the launchpad
    (*Coming back*): the open tab; whether the closed chats show; the
    window's first row; the row picked, by what it is (a chat's, a
    piece's or a role's task, a need's object), and whether the list
    holds the focus; the chat whose row is wanted; the chat being
    closed from its row, until its answer; whether the keys stand
    (`keys.md`, 7); the view's events `Picked { row }`, `Tab { tab }`,
    `ClosedChats { shown }` and `Keys { shown }` (`../host.md`, 1). The
    close's confirmation and the rename are the root's (`chat.md`, 1,
    *Renaming*; `keys.md`, 4).
- **Commands from a bare word** (the user's request of 2026-12-05, as
  Claude Code's agents panel, `claude agents`, does; a chat lists them
  from "/" alone, as Claude Code's does): while a project's launchpad's
  box holds one word, no white space and no leading "/", and no
  place not yet started, rename or other list stands, the commands
  offered whose names begin with "/" and the word, byte for byte as
  the "/" list matches, stand under the box in the quiet line's
  place: "t" lists `/talk` and `/theme`, "sp" `/speed`. It is
  the commands' list (`README.md`, 2, *The list*) holding those alone,
  in its order, the first active, none faint. Up and Down move the
  active one, the rows out of reach. Tab or Enter puts its name in the
  box in the word's place, the caret at its end, as if typed: nothing
  is sent or run, and the "/" list stands with it active, so that a
  second Enter presses it (the user's word of 2026-12-05). So while it
  stands Enter never sends the word as a chat. A letter that leaves no
  command matching, or a space, takes it away, and Enter sends the
  words as a chat again (`README.md`, 1, *Enter*). Esc closes it and
  keeps the words, until the box holds no such word. With no project,
  where Enter starts no chat, no word lists them.
- **Another project:** `/project` and its list are `projects.md`'s.
- **The terminal's notes** (`../../pages/chat/terminal.md`, 1, *The terminal's
  notes*) follow the open tab, each in `tui-note`.

## 8. Open questions

- **A need's asker on its row** (5): "asked by the change" or "asked by
  Kit", as the Pair and Team mockups draw it, once a read names who asked
  (`../../pages/needs-you.md`, 1, *The card*: the goal, role or asker joins
  the web's from line as their reads come). Default: the age alone.
- **A chat's question's reason** (`chat.md`, 2, *The chat's question*): a
  chat's page watches no decided document, so its question says no
  reason. Default: none until a chat's page reads its project's.
- **Closing a chat with work from its row** (`keys.md`, 3): a
  chat with a live delegate is offered no `/close` on its row, and `d`,
  Delete and Backspace there close nothing, since the TUI asks no delegate's fate and a chat in
  a copy asks what its work needs on the chat (`copy.md`, 9). Default:
  close it from the chat, or on the web, until the launchpad can ask
  what the chat's own close asks.
- **Older closed chats** (4, *The closed chats*): the closed read pages
  by replacing its page, and stops reading again as chats close once it
  has paged, so Chats lists its first page alone. Default: older ones
  on the web's Chats page, until Home's chats keep more than a page.

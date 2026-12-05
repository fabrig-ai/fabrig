# The TUI's launchpad

The TUI's first screen once signed in, or while it signs in from the
engine's link: the root at `Home { project }` (`../host.md`, 1, *Its
pages*), drawn from `../../../draft/surfaces.md`, 11.1. Its mockup is `../whole-story/launchpad.html`, with
`../whole-story/pair/` and `../whole-story/team/` beside it, whose words,
parts and order bind and whose figures don't. It shares its foot, the
box and the quiet line or a list, with a chat, and its commands are the
TUI's (`README.md`, *The foot* and *The commands*). Its words are said as
`README.md`, *Its words* has them: the view's shared surface,
`temper_client_view::shared`, wherever the browser says the same thing.
Every frame below is illustrative: its words and look are refined on
the recording (`../../../draft/tui.md`, section 5).

## 1. The screen

Illustrative, a person in two projects, Hello and shop, on Hello's:

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  127.0.0.1:8367

 4 pieces of work landed since you last looked. One thing needs you.
 CSV export is in review.
                                   written by the status agent 07:42 · /brief

 Where you left off
   Away mode, a chat · today 08:12 · waiting on you
   csv-export, a goal · Fri 18:40 · Working

 Needs you
   ? csv-export: comma or semicolon? · asked 20 min ago   /needs walks them
   Also 2 in shop · /project shop

 Start
   /ask   Ask temper

────────────────────────────────────────────────────────────────────────────────
❯ What do you want to do in Hello?  / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Claude Opus 5.5 · high                   1 needs you · /needs
```

- **Its parts, in order:** the header (`README.md`, 3); then the
  sections (`tui-spaced`, a blank row between two, and one between the
  header and the first): the headline (3), Where you left off (4), Needs
  you (5), Team on PROJECT (7) and Start (7); then the notes (7); then
  the foot (`README.md`, *The foot*).
- **Where it departs from its mockups,** each for a reason: it is one
  project's, the root's, where the mockups and
  `../../../draft/surfaces.md`, 11.1 hold the brief, Where you left off
  and Needs you across the person's projects: the user's word of
  2026-12-02, "what about limiting the launchpad to 1 project? we could
  have a /project command and save the last visited project", after
  every row named the same project (2); so the headline and the brief
  are the project's Home's (3), no row names a project (4 and 5), other
  projects' needs are one line under Needs you (5), `/project` goes to
  another (7, *Another project*), and the TUI opens on the project last
  visited (`../host.md`, 1, *Its pages*); the header is two lines,
  the mark, the build and the place, and names no project (`README.md`,
  3), where the mockups frame the project and the deployment, the
  project named on the quiet line: the user's request `tui-14` of
  2026-11-15; what
  is open in a row is its state as Home words it; a need's row says when
  it asked, "asked 20 min ago", and not who, since no read names the
  asker (8); the quiet line names the link's state, "● Live", as the
  Pair mockup does, first, at the row's start, where the mockup has it
  after the model: the user's request `tui-21` of 2026-11-15 has it in
  one place on every screen (`README.md`, *The link's state*); the sections keep the at-scale mockup's order, Where
  you left off before Needs you; "Landed this week" (Pair's) is not
  drawn, not being in `../../../draft/surfaces.md`, 11.1; Team on
  PROJECT's columns are its rows' names, the areas each holds and its
  line, where the mockup words an area as a phrase ("tests and proof"),
  since an area's name is a label's (`../../../domain/areas.md`, 2), and its
  rows are at most four (7); and Where you left off lists no talk with a
  role, which no read lists (4).

## 2. Its reads, the root project's

- **Its project:** the root's, `Home { project }`, the one the TUI
  opens on (`../host.md`, 1, *Its pages*) or `/project` goes to (7,
  *Another project*). Every section, the box and the quiet line are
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
  reads them (`../../pages/home.md`, 1): the project's status and its
  `Looked`, the project's needs watch and the forge's approvals, its
  decided documents, which a walked need's reason reads
  (`../../pages/needs-you.md`, 1, *Why it reached you*), its composer
  and picker, and its chats, which start Ask temper's chat and give To
  begin and `/chats` theirs; but not the browser's lists of the
  project's goals, milestones and changes, which it draws nothing from;
  so its facts (`pages::home::facts`) count the project's needs, and
  the needs (`pages().needs().needs(inbox, approvals)`) and
  `shared::need_prompts` hold the project's alone, in Needs you's order.
  Beside them:
  - *the left-off reads,* `pages::launchpad::LeftOff`: two watches of
    jig's `Tasks` in the root's project: the person's chats,
    requester the person, the chat template's label and the order
    `Activity`; and the person's goals, requester the person, the goal
    template's label, `tracked` and the order `Activity`; each window the
    client's `rows` limit, as Home's chats read theirs. The labels are
    the project's templates' (`jig_client::shapes::template` of
    `shapes::CHAT` and `shapes::GOAL`): the stock's chat, Ask temper and
    ended design sessions on the record also carry the chat's label.
  - *the team's reads,* for Team on PROJECT (7): Team's roles' watch and
    the project's document, which every project page reads
    (`../../pages/team.md`, 1, *Its reads*); each listed role's Now, read
    as Team reads them, which Team alone read before; and the project's
    findings document, for its areas and triager (`../../pages/talk.md`,
    3).
  - *the other projects' statuses,* only while the TUI's list of
    projects stands (7, *Another project*), as the last
    `boundary::Event::Projects { open }` the TUI's host gave says: the
    subject `status` of each of `me`'s projects but the root's, the
    first `all_home::ACROSS` of them in `me`'s order, watched as Home on
    All projects watches them (`../../pages/home-across-projects.md`, 1,
    *Its reads*), but with no `Looked`. The list says when each was last
    active and shows no brief, and a look moves the project's `previous`
    and `seen`, so one sent from the list would have that project's
    Home, opened from it, count what landed from the list's glance
    rather than from the person's last look there. `open: false` leaves
    them, and a Home entered while the list stands reads them again.

  Leaving Home leaves none of the launchpad's own (*Read once, then kept
  by watches*, below).
- **Read once, then kept by watches** (the user's word of 2026-12-04,
  agreed on 2026-12-05): the launchpad's state is the TUI's for its run,
  not Home's page's, so that coming back from a chat draws it at once,
  with no "Reading" and nothing moving in.
  - *Opened* as Home is entered with the launchpad given: at the start,
    and on `/project` (7, *Another project*), as above.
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
    a walked need's reason reads, and Home's chats, which To begin, Ask
    temper and `/chats` draw on. The browser Home's lists of the
    project's goals, milestones and changes, which the launchpad draws
    nothing from, it never opens (above), so they take none of a chat's
    room.
  - *Until:* they are left as the root goes to another project's Home,
    whose own open as at the start, or back to the start's address
    (`../host.md`, 1, *Its pages*). The other projects' statuses stand
    only while the list of projects does (above).
  - *The look:* coming back is the launchpad shown again, not Home
    entered again (`../../pages/home.md`, 1.1, *The look*): no entry
    look goes and the sitting kept for the entry stands, so neither the
    headline nor the brief moves on return. While away no look goes; on
    return one goes at once, then every 10 minutes, as for Home shown
    again after being hidden.
  - *Later reads join them:* a read the launchpad opens later, a tab's
    the first time it opens, the brief's once it has one, is kept the
    same way from then.
  - *Their room* (the user's word of 2026-12-05): the terminal's client
    holds 48 watches and 50 handles, 17 more than the browser's 31 and
    33, and the engine's room per stream is 48 to match
    (`../../../protocol/configuration/limits-client.md`, 1). The 17 are
    the launchpad's, the domain's `Limits::launchpad`: its kept reads hold
    them beside the page that stands, so that a chat keeps the room it
    had when Home's reads were left: the tasks it delegated followed live
    are at most the client's watches less the 7 it keeps for `me`, the
    accounts, the chat's own and its run's, and less the launchpad's 17:
    24, as before and as in the browser (`delegation::bound`). The kept reads
    hold about ten watches (the project's status, its needs watch, the
    two left-off watches, Home's chats, the roles' watch, the project's
    document, decided, findings): the launchpad and the session hold 17
    engine watches, `me`'s among them, and an idle chat beside them 19,
    as the host's fixture counts them; a role's Now is a read, its handle
    given back at its answer, so the roles listed take none. The rest of
    the 17 is for the later reads that join them. A launchpad that would
    keep more than 17 is the user's to size, never a chat's room taken.
  - *Seen from the pages:* while another page stands, the root's page
    surface answers for that page as before: `Pages::home()` and
    `left_off()` are `None`, and what a chat or a talk holds of its own,
    its inbox and its chats among them, is its own, so that no read or
    word of a chat's is the launchpad's, nor the other way.
  - *The browser unmoved:* no other shell gives `Event::Launchpad`, so a
    browser's Home leaves its reads on leaving, as every page does.
- **Other projects' needs** are counted by the session's own needs
  watch, unfiltered, which every page holds for the rail's count: for
  each of `me`'s projects, `Session::count(client, approvals,
  project)`, the count a chat's quiet line gives its project
  (`../../pages/needs-you.md`, 1). They give Needs you's last line (5)
  and the list's needs (7, *Another project*). Home keeps no unfiltered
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
  projects standing or gone (7, *Another project*);
  `Pages::left_off(&self) -> Option<&launchpad::LeftOff>`, `Some` on a
  Home that holds them; `LeftOff::chats(&self, client: &Client) ->
  Option<&c::Tasks>` and `LeftOff::goals(&self, client: &Client) ->
  Option<&c::Tasks>`, each `None` until its watch has delivered;
  `pages::launchpad::answered(root: &dyn Root, project: u32) -> bool`,
  for the start's wait (*Drawn together at the start*, below);
  `pages::launchpad::activity(root: &dyn Root, project: u32) ->
  Option<Option<Wall>>`, another project's last activity as its status
  read for the list says it: `None` until that status is delivered,
  `Some(None)` where it holds neither `last_landed` nor `last_main`
  (`../../forge/records.md`, 11), else the later of the two;
  `pages::home::facts(root, project, wall)` and its `brief()`, as the
  browser's Home reads them; `Session::count`, for the quiet line's
  count and other projects' needs; and for Team on PROJECT (7),
  `team::shown_at(root, project, wall)`'s `roles`, each with its Now,
  and its reader's `Person` with what waits on them, and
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
  the launchpad draws the header and, in the headline's place, one line,
  "Reading PROJECT…" (`tui-hint`), PROJECT the root's project's name in
  `me`, and no other section; then its sections are drawn together, so
  that none moves another as it comes.
  - *The start's reads:* the headline's and the brief's, the project's
    status as Home's facts read it; Where you left off's chats and goals
    (`LeftOff`); Needs you's needs, the project's needs watch and the
    forge's approvals, with the task each listed need's asking names,
    whose title its line says (`shared::need_line`);
    Team on PROJECT's roles' watch, the project's document, each listed
    role's Now and the project's findings document (7); and the
    project's ways (`forge().ways`). A
    read answers as `../../pages/README.md`, 4 has it, whole and with its
    value, an empty value counting; one that ends without its value is
    no answer, and the wait runs to its bound; a read the domain does not
    ask, a status of a project To begin or the task of a need that names
    none, is none to wait for, and neither is the session's count of
    other projects' needs, whose line comes as it answers.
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
  - *Around it:* before `me`, "Connecting to PLACE" stands (3); with no
    project nothing is waited for (7, *No project yet*), nor out of date
    (3). The sign-in not kept and the notes stand as ever; the
    playground's banner comes with the sections. Rows not drawn are none
    of the list (7, *The list*), and the commands are offered as their
    reads say. The line claims nothing empty (`../../pages/README.md`,
    4).

## 3. The headline

The launchpad's first section, under the header (`README.md`, 3), with
no head: what the framed header held inside it before the user's request
`tui-14` of 2026-11-15, its parts in this order, each left out when
absent, and the section left out when none is drawn. The project's name
is the quiet line's, and the address the header's second line.

- *Home's headline,* once the project's needs have answered: its landed
  sentence and its needs sentence, as the browser's Home on the project
  says them (`shared::home_headline`, 2, *The view's words*), "4 pieces
  of work landed since you last looked. One thing needs you.", one
  paragraph, never the brief's sentence, the headline being code's;
  before the project's status is delivered, the needs sentence alone,
  as Home's. While the needs have not answered, nothing
  (`../../pages/README.md`: no page claims empty before its read
  answers).
- *with a brief new to the person* (`home::Facts::brief`, as Home's
  lede takes it): its `sentence`, one paragraph, "CSV export is in
  review."; then the byline "written by the status agent HH:MM ·
  /brief" (`tui-byline`, aligned to the end), HH:MM the brief's `at` in
  the view's clock (`../../view.md`, 6, *clock*), and " · /brief" in the
  byline's paint. With none new, neither paragraph nor byline.
- *`/brief` opened* (the user's word of 2026-12-01, "the full brief
  renders a bit weirdly"): in the sentence's place, the brief whole, its
  `sentence`, a paragraph, then its `lede`, a paragraph, both in the
  headline's paint; then the byline, without " · /brief". So the brief
  opens where it stood, on the sentence the headline said, and the
  sections under it move down once, as it opens. It stands until the
  next send or screen, as a note does (7), and is offered while the
  header holds a byline (`README.md`, 2, *The TUI's own commands*).
- *while the start reads* (2, *Drawn together at the start*): "Reading
  PROJECT…" alone, in the headline's and the briefs' place.
- *before `me`:* "Connecting to PLACE", PLACE as the header's second
  line names it (`README.md`, 3), the state "Connecting";
  *out of date,* in front of a box: the view's "This temper is out of
  date: run the temper the engine runs.", the state "Out of date"; out
  of front, the screen of a build refused stands in the launchpad's
  place (`refused.md`);
- *a sign-in not kept,* when the credential's write failed: the line
  "This sign-in could not be kept: the next temper asks for a link
  again." (`tui-refused`).
- *in front of a box,* the playground's project has no brief and no
  headline: its banner stands in their place (`../box.md`).

## 4. Where you left off

The first of the sections: the term "Where you left off" (`tui-head`)
and under it the conversations the person can go back to in the root's
project, at most three, newest activity first, the lower task first
between two of one time: of the person's chats (`LeftOff::chats`), those
that have not ended, and never one this run closed by `/close`, left
out from the frame the TUI goes back to the launchpad on, before its row
reads ended (`chat.md`, section 1, *Closing*); and the person's newest goal, of their goals
(`LeftOff::goals`), the one not ended with the newest last activity,
among the rows the read holds. Each is a row, an unnumbered item of a
list under `tui-left-off`, whose mark is a space, so that its words
stand two columns in:

- *no project:* every row is the root's project's, which the quiet line
  names, so none names it (the user's word of 2026-12-02);
- *what it is and when:* its title, ", a chat", a design session on the
  record among them (`design-session.md`, 1), or ", a goal", " · " and its last activity
  in the view's *dated* form (`../../view.md`, 6: "today 08:12" today, "Fri
  18:40" in the week, the date before), then " · " and its state as
  Home's Chats row words it (the view's `shared::chat_state`), what is
  open in it, all but the title in `tui-hint`;
- *no number* (the user's word of 2026-11-27): no row draws its place
  among the section's rows, and no command takes it, since it moves as
  rows come and go: Up from the box reaches the rows and Enter opens one
  (below; `README.md`, 2, *Words after a command that takes none*). The
  row's words are cut at a word with "…" at the row's end.

Left out with no such conversation, and while neither read has
answered. A talk with a role (`../../../draft/surfaces.md`, 11.1 and 11.3) is
not listed: no read lists the talks a person has open (`../../pages/talk.md`,
4), and `/talk NAME` opens a role, and its open talk with it
(`README.md`, 2, *`/talk`*).

Its rows are the first of the launchpad's list: Up from the box reaches
the newest, and Enter on a chat's row opens it (7, *The list*).

## 5. Needs you

The next section: the term "Needs you" and a row a need of the root's
project, at most five, in Needs you's order (`Session::needs`,
the inbox's cards then the forge's approvals and follows' asks, those
marked later last),
each as the view's `shared::need_prompts` reads it:

- *its mark* (`tui-signal`): "?" for a question, "$" for money, a task
  held on its budget, "✓" for a sign-off, a change waiting for the
  person's review on the forge, and "•" for any other kind (a proposal,
  another hold, a person's task). A kind the engine adds later takes its
  mark then (`../../../draft/surfaces.md`, 11.1);
- *no project,* as Where you left off's (4);
- *its words* as Home's lines say them, "TITLE: SHORT"
  (`shared::need_line`);
- *when it asked,* " · " and "asked AGO" (`tui-hint`), AGO its `since`
  in the view's *ago* form (`../../view.md`, 6): "asked 20 min ago", "asked
  just now", "asked at 08:12", "asked yesterday", "asked Tue"; left out
  with no `since`. It is cut with the row's words, from their end;
- *overdue,* " · overdue" (`tui-signal`) after when it asked, where the
  need's bound is *overdue* and has passed by the view's clock: a card's
  inbox row's bound, a sign-off's approval row's `bound`, a follow's
  owner row's `bound` (`../../forge/records.md`, 12; `../../forge/README.md`,
  4.2, its mark "•"), every kind of need alike, as Needs
  you's page marks them (`../../pages/needs-you.md`, 1.2; the user's
  answer, 2026-11-30). It is kept whole: the row's words are cut before
  it.

The section's last need's row ends with "/needs walks them" (`tui-hint`) at the
row's end, the row's words cut at a word with "…" where they and two
spaces would not leave it room, and left out where that would leave the
words fewer than 24 columns. A row says no reason: its reason is the
walk's (6).

- *Other projects' needs* (the user's word of 2026-12-02): while
  another of `me`'s projects has open needs, by the session's count of
  it (2, *Other projects' needs*), the section ends with one line, no
  row of the list (7, *The list*), its mark a space as Where you left
  off's rows': "Also N in P · /project P" (`tui-hint`), N that
  project's count as the quiet line says one, "2" or "3+", and P its
  name in `me`; where two projects or more have them, "Also N in M
  projects · /project", N their counts together, "+" after it where
  one is cut, and M how many they are, since the list says each's.
  With no need of the root's project it stands alone under the head,
  "N in P · /project P" or "N in M projects · /project", no "Also"
  before nothing. It is cut at the row's end with "…", as a row's
  words are.
- *Left out* while nothing needs the person in the root's project and
  no other project's count is above none, and while the project's
  needs' read has not answered.
- *The quiet line's count* is the root's project's
  (`Session::count`), as on a chat (`README.md`, 1, *The quiet line*):
  other projects' needs are this line's alone.

## 6. Walking what needs you

`/needs`, or Enter on a need's row of the launchpad's list (7, *The
list*), which shows that need first: a prompt a need, under the box in the quiet line's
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
  (`/needs?project=P`, `address::print`) through the opener, then "2. Next".

A choice taken, or "Next", shows the next need the walk has not shown;
with none left the walk ends and the TUI notes "Nothing else needs you."
(`tui-note`) until the next send or screen. Esc ends the walk. "Tell it
something else" sets the question aside: the box's next words answer it,
as a chat's question's words do, and the walk goes on after the send.
Words typed while a prompt stands end the walk, the box keeping them.
`n` types on every screen, the user's word of 2026-11-27: no bare
letter starts the walk. On a chat a chat's question is its own.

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
- **Team on PROJECT** (`../../../draft/surfaces.md`, 11.1: "each role, its
  area and its Now in a line"), after Needs you, while the launchpad has
  a project with a live standing role, or an area its person holds: the
  term "Team on PROJECT" (`tui-head`), PROJECT the root's project's name,
  and under it a row each, an unnumbered item whose mark is a space, as
  Where you left off's (4), at most four:
  - *its rows,* the project's live standing roles in Team's order
    (`team::shown_at`'s `roles`, `../../pages/team.md`, 1, *Standing roles*),
    then, while the person holds an area of the project, theirs, which
    keeps its place where the roles fill the rest;
  - *its name:* a role's name (`tui-name`), or "You" on the person's,
    padded with spaces to the longest of the section's names and three
    more;
  - *its areas:* the names of the areas it holds (`team::areas`;
    `../../pages/talk.md`, 3), in the areas' order, joined by ", ", then
    "triage" where it is the project's triager (`tui-hint`), padded to the
    longest of the section's and three more; a column left out where no
    row holds one;
  - *its line* (`tui-hint`): a role's, its Now's first line, as Team's row
    reads it; the person's, what waits on them in the project, as Team's
    person line says it, "Two questions wait on you." (the view's
    `shared::person_line`, `../../pages/team.md`, 1, *A person's line*);
    none while unread.

  The row's words are cut at a word with "…" at the row's end. Left out
  while the roles' watch has not answered, and with no row.
- **Start,** the next section, while the launchpad has a project: the
  term "Start" (`tui-head`) and a row each for the TUI's commands that
  start work, its name (`tui-name`) padded with spaces to the longest of
  the rows drawn and three more, then its words (`tui-hint`), no "/draft"
  (`design-session.md`, 1): "/talk", "a role, about its area", while the project has a live
  standing role (`README.md`, 2, *`/talk`*); "/ask", "Ask temper"; and
  in front of a box, while `/web` is offered, "/web", "Open temper in
  your browser" (`../box.md`, *`/web`, temper in the browser*).
- **The list** (the user's word of 2026-11-27: the sections are a list
  above the box): the rows of Where you left off (4), Needs you (5), Team
  on PROJECT (a role's row: the person's "You" acts on nothing and is
  none of it) and Start, in that order; the headline and the notes are
  none of it. The box is the only node of the launchpad a person acts
  on (`README.md`, *The box*); the list's keys are the host's, read
  before skein's key reader (`../host.md`, 1, *A key*), Ctrl-p and
  Ctrl-n as Up and Down (skein's `ui/screen.md`, 6.2, *Emacs's keys*).
  `/chats` still opens any live chat of the project; what needs the
  person is walked, answered in its chat or on the web.
  - *Into it:* Up on the box with its caret on the box's first line,
    or Down with its caret on its last (the user's word of 2026-12-02),
    the box empty or not, while no list stands under the box, moves the
    focus to the list's first row, the newest conversation, so that Up
    then Enter reopens it. Skein moves no caret between a text area's
    rows (skein's `ui/screen.md`, 10, *A text area's rows*), so until it
    does, the caret anywhere in the box is on its first line and on its
    last. With no row, Up and Down are as they were.
  - *Drawn:* the row with the focus carries `tui-picked`: the focus's
    mark `❯` in its list mark's place, a need's own mark kept after it,
    and its words in the accent, across the band where the theme has one
    (`../theme.md`). The box keeps its words, never cleared, drawn
    without the focus: no caret, its words dim (`tui-hint`). The quiet
    line's right half says "Enter opens · Tab sections · Esc back to the
    box" (`README.md`, 1, *The quiet line*); on a chat's row, "Enter
    opens · /rename · /close · Esc back to the box", the commands that
    act on it (*On a chat's row*, below), "/close · " left out where
    `/close` isn't offered for it.
  - *Moving:* Up and Down move a row at a time, falling through from
    one section to the next; Up at the first row and Down past the last
    row go back to the box, so that the list goes round through the box
    (the user's word of 2026-12-02). Tab moves to the next section's
    first row, staying in the last section; Shift-Tab to the section
    before's first row, and in the first section to its first row.
    PgUp and PgDn page the body, as anywhere.
  - *Enter, or Right,* acts on the row, and the focus goes back to the
    box: a chat's opens it, `Act::Go` to its
    `Chat { task }`, followed as a chat chosen from `/chats` is; the
    goal's opens its page on the web, as `/open` does;
    a need's starts the walk from it (6); a role's opens a talk with
    it, `Act::Go` to its `Talk { project, task }`, as `/talk`'s choice
    does (`README.md`, section 2, *`/talk`*); a Start row does what its
    command pressed does: `/ask` goes to its
    place not yet started, `/talk` opens its list, `/web` the browser.
  - *Out of it:* Esc goes back to the box and its words; so does a key
    that types (a character, a paste, Backspace, Delete but on a chat's
    row (*On a chat's row*), or a shell's
    key that deletes or puts back: Alt-Backspace, Alt-d, Ctrl-w, Ctrl-k,
    Ctrl-u, Ctrl-d or Ctrl-y, `README.md`, 1, *The focus*), which then
    acts in the box, the caret at its words' end first.
    Words that begin with "/", typed so, keep the row picked as the
    object in focus, `tui-picked` still drawn, so that `/open` opens its
    page (`README.md`, section 2, *`/open`*), and `/rename` and `/close`
    act on a chat's; other words and Esc on a
    command's list clear it, and leaving the launchpad keeps it for the
    return (*Coming back*, below). A row no longer
    drawn, a chat ended or a need answered, returns the focus to the
    box. Left and any other key do nothing in the list, the keys that
    move the caret by a character or a word among them.
  - *On a chat's row* (the user's request of 2026-12-02, "basic editing
    in the launchpad, e.g. renaming a chat and deleting it (closing)",
    after `d`, a space and Backspace on a chat's row each went back to
    the box): a chat's row of Where you left off
    (4), picked, in the list or kept by words that begin with "/", is
    the object `/rename` and `/close` act on, the TUI's own, each
    offered only then, after `/open` (`README.md`, 2, *Offered*), their
    words "Rename this chat" and the chat's own close's, "Close this
    chat; it stays in Chats" (`shared::description`). `/close` is
    offered while the chat has no delegate, as a chat offers it, read
    from its row's line: no live task below it; one with work under it
    is closed from the chat, whose close asks what that work needs
    (`copy.md`, 9).
    - *`/close`,* pressed or sent whole, and Delete on the row while
      the list holds the focus, ask the chat's own confirmation: the
      root prepares the chat's close as a chat's `/close` does
      (`jig_client::shapes::close_chat`, the chat alone, no delegate
      named, the reason "Chat closed"), and its confirmation stands
      under the box as on a chat (`README.md`, 2, *A command's list*):
      "Close this chat? It stays in Chats.", then "Close", active, so
      that Enter confirms, and "Keep it open". The row stays picked
      under it. Delete on a chat's row where `/close` isn't offered does
      nothing; Backspace and every other key that types go back to the
      box on every row, a chat's too.
    - *"Close"* sends the close, and the TUI keeps the chat as closed
      by the person until the root's answer, as on a chat (`chat.md`, 1,
      *Closing*). Answered done, the notice "Closed TN · TITLE" (TITLE
      as `/chats` lists the chat), Where you left off leaves it out from
      that frame, and the pick moves on: to the row that followed it in
      the list, else the one before it, the list holding the focus, so
      that Delete again closes the next; with no row left, the focus is
      in the box. Answered otherwise, refused or lost, the row stays
      picked and the notice says why, the refusal in the view's words
      (`chats::outcome_text`). Leaving the launchpad before the answer
      clears it, and the answer then gives no notice, as on a chat.
    - *"Keep it open",* or Esc on the confirmation, closes it and sends
      nothing; the row stays picked and the focus where it was.
    - *`/rename`,* pressed or sent whole, renames the chat as a chat's
      `/rename` does (`chat.md`, 1, *Renaming*): the box holds the
      chat's name to edit, the caret at its end, and its placeholder
      says "New name for TN · Enter renames · Esc keeps it", the row
      still picked; Enter renames it and Esc keeps the name. Either
      way, and once a rename is answered, the list holds the focus
      again on the row, its new name drawn once it comes, and the box
      has its words back.
  - *Back from a chat* (the user's word of 2026-12-02): Left at a
    chat's box's start (`README.md`, 1, *← at its
    start*) comes to the launchpad wanting that chat's row in Where you
    left off (4). The first frame that draws Where you left off picks
    it, the first frame back, its reads being kept (2, *Read once, then
    kept by watches*), the list holding the focus as when Up enters it,
    so that Enter goes straight back; the box keeps its words, dim. With
    no row for it there, the focus is in the box, as from `/new`. A key
    given before that frame, or leaving the launchpad, drops the want,
    so the focus never moves from where the person last saw it.
  - *Coming back* (the user's word of 2026-12-04, agreed on
    2026-12-05): the launchpad comes back as the person left it, its
    sections drawn from the kept reads in the first frame back (2), the
    row they left picked. Leaving keeps the row picked and whether the
    list holds the focus: Enter or Right on a chat's or a role's row,
    which goes to its chat or talk, keeps that row picked, the list
    holding the focus; any other way out keeps the pick as it stood, none
    where the focus was in the box. Coming back from a chat, a talk or a
    place not yet started, the first frame draws that row picked, the
    focus where it was, and the box its words (`README.md`, 1, *Its words
    kept*); but Left from a chat wants that chat's row (*Back from a
    chat*), and `/new` comes back with the focus in the box and nothing
    picked, a new chat being its errand. A row no longer drawn, a chat
    ended or closed elsewhere while away or a need answered, is not
    picked: the focus is in the box. Another project's
    launchpad, by `/project`, starts with nothing picked. Until the
    launchpad has tabs, its sections are the one tab the person comes
    back to.
  - *Its state,* `Tui`'s, kept for the run across leaving the launchpad
    (*Coming back*): the row picked, by what it is (a chat's, the
    goal's or a role's task, a need's object, a Start row's command),
    and whether the list holds the focus; the chat whose row is wanted;
    the chat being closed from its row, until its answer; the view's
    event `Picked { row }` (`../host.md`, 1). The close's confirmation
    and the rename are the root's (`chat.md`, 1, *Renaming*).
- **Another project, `/project`** (the user's word of 2026-12-02, "we
  could have a /project command"): the TUI's own command, offered on the
  launchpad with a project while `me` names two projects or more
  (`README.md`, 2, *The TUI's own commands*), its words "Open another
  project". It takes words, as `/talk` does.
  - *Its list,* the picker and the names' completion at once:
    `/project` pressed, or sent alone, leaves "/project " in the box,
    its caret at the end, and while the box's words begin with
    "/project " the list stands under the box in the quiet line's place
    (`tui-list`), an options menu after the box named "Projects", with
    no head, as the commands' list is (`README.md`, 2, *The list*):
    `me`'s projects in `me`'s order, the root's left out as `/chats`
    leaves out the open chat, each item named "/project NAME"
    (`tui-command`), so that completing it fills the box, and, as its
    words (`tui-option`), its open needs, "2 need you" as the quiet line
    says a count (2, *Other projects' needs*), left out at none, then,
    after " · ", its last activity (`pages::launchpad::activity`) in the
    view's *dated* form (`../../view.md`, 6), "today 08:12", "Fri 18:40",
    or "nothing yet" where its status holds none, left out until its
    status is read. The words after "/project " match the projects whose
    names begin with them, ASCII letters' case aside, the first active,
    the rest kept in their places, disabled and faint, as the commands'
    list keeps them. While it stands the box keeps the focus: Up and
    Down move the active project among those that match, Tab completes
    its name (skein's `ui/screen.md`, 6.2), Enter takes it, Esc closes
    the list and clears the words, and words that no longer begin with
    "/project " close it. Pressed, "/project " is left in the box, where
    `/talk` pressed clears it: the list stands under it, so the name
    never reads as doing nothing, which `tui-20` refused
    (`README.md`, 2, *Not yet started*), and one list is both the
    picker and the completion.
  - *Taking one,* Enter on the list or `/project WORDS` sent whole: the
    root goes to `Home { project }` of the first project the words
    match, `Act::Go`, the box cleared, and the launchpad is that
    project's, each section drawn as its read answers (2, *Drawn
    together at the start*: the start's wait never begins again). With
    none matching, the notice "No other project is named WORDS ·
    /project lists them" (`README.md`, 1, *The notice*), and the box
    keeps its words, as `/talk WORDS`'s does.
  - *Its reads:* the host gives the root `boundary::Event::Projects {
    open: true }` in the report after which the list first stands, and
    `open: false` in the one after which it no longer does, leaving the
    launchpad among them, so the other projects' statuses are read only
    while it stands (2).
  - *Its state:* none of `Tui`'s: the box's words say whether it stands,
    and the host keeps whether it last told the root it was open.
- **The terminal's notes** (`../../pages/chat/terminal.md`, 1, *The terminal's
  notes*) follow the sections, each in `tui-note`.

## 8. Open questions

- **A need's asker on its row** (5): "asked by the change" or "asked by
  Kit", as the Pair and Team mockups draw it, once a read names who asked
  (`../../pages/needs-you.md`, 1, *The card*: the goal, role or asker joins
  the web's from line as their reads come). Default: the age alone.
- **A chat's question's reason** (`chat.md`, 2, *The chat's question*): a
  chat's page watches no decided document, so its question says no
  reason. Default: none until a chat's page reads its project's.
- **`/project` on a chat or a talk** (7, *Another project*): offered on
  the launchpad alone, whose project it is, and whose Home reads the
  list's statuses. Default: `/new` first, then `/project`.
- **Closing a chat with work from its row** (7, *On a chat's row*): a
  chat with a live delegate is offered no `/close` on its row, and Delete
  there does nothing, since the TUI asks no delegate's fate and a chat in
  a copy asks what its work needs on the chat (`copy.md`, 9). Default:
  close it from the chat, or on the web, until the launchpad can ask
  what the chat's own close asks.

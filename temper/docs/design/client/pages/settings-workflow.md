# How work runs

This document holds how work runs, split from [`settings.md`](settings.md).

## 1. How work runs

The settings, their revisions and their proposals are
`../../protocol/configuration/settings.md`, and jig's
`domain/engine/settings.md`; the draft is `../../draft/configuring.md`,
section 5.

Ask temper is reached from the rail and the phone's tab bar
(`../view-navigation.md`, 1). The ways offer "Describe a way" and "Change"
where the project has a home repository: each opens a new chat in its own
copy of it, which writes the way's files and offers their change
(*Your own*, below; `../../draft/describe-a-way.md`); Rules by path's
"+ A rule" opens one for the project's landing rules. No control here
changes a stored setting: a project's settings are its `.temper/`,
changed by a landing (`../../draft/project-as-code.md`, 2 and 8).

- **The page,** `Settings { project }` (`settings.md`, 1), is How work runs,
  the project's process (`../../draft/surfaces.md`, section 7), its look the
  whole story's `web/whole-story/how.html` and `pair/how.html`
  (`../web/look.md`, *How work runs' look*). It draws what the engine
  holds (`../../draft/whole-story.execution.md`, section 2).
  - *Its top* in the browser has the kicker "PROJECT · how work runs", the
    heading "Say how you work. Agents do the rest.", and the lede
    "Decide in which ways your agents should work, and what the path to a
    landed change should be. Any work you task your agents to do will
    follow one of these ways." Below the intro, the project tabs link How
    work runs and Repositories (`settings.md`, 1).

  Below the tabs, the sections in order, 44 px apart:
  - *The project's ways:* "In PROJECT", beside it "the N that come
    with temper" when stock runs, or "the N in .temper/ways.toml" for
    the home's own catalogue, N its offered count. Before the watch
    answers only the head stands. An ended watch or an unread catalogue
    instead says "The ways can't be read now.". Where the panel has
    `stock` (`../forge/records-stock.md`, 1), under the head, small, the
    domain's line (`../../domain/forge/temper-dir-stock.md`, 4):
    "PROJECT's .temper/ at C12 isn't read: WORDS; PROJECT runs by
    temper's stock until a landing fixes it.", C12 its commit's first
    twelve hex digits and WORDS its words.
  - *The rows* show `offered`'s headlines in offer order. On the web
    they are horizontal tabs above the selected way's pane. The pane
    shows the way's `line`, not reworded, with its `path` and key
    (`chat/conversation.md`, 3; `../web/look-settings.md`, 1). A way
    without a path shows only its line and available acts. Select a way
    in place; Left and Right cycle through the tabs, and Home and End
    jump to the first and last, selecting and focusing the destination.
    Keep selection by way, not its position after an edit.
  - *Your own, in the browser:* ask an agent in a temper chat to write
    the project's own ways in `.temper/`. A single Examples card opens
    the nine shipped examples beyond the four stock ways: their names,
    lines and paths over the same rail. A defaults example previews the
    first way it accompanies. A standing role's grant has no path. The
    dialog changes nothing. The browser has no catalogue edit or batch
    controls; the next landed change to `.temper/` moves the watch.
  - *Edits, in the line client only,* are available only with `may_change` and a known
    `written_default` (`../forge/records.md`, 13). "Move earlier" (named
    "Move NAME earlier") is absent on the first offered row. "Change",
    offered where the project has a home repository too (*Your own*),
    opens `NewChat` with "Help me change the NAME way in .temper/. Show
    it to me as it runs now and as you change it.", NAME the way's name,
    held as *Your own* says; it does not send them or submit this
    batch. "Remove" leaves
    the row, pill "removed", and fades the pane; "Put back" restores
    it. Where removal would leave no chat exit, disable it with "A
    chat needs at least one way to offer". Take exits from the last
    matching `WaysBatch` answer, or `offered`'s exits before any edit;
    never guess at an unanswered batch. Removing the way the catalogue
    names as default clears the key; putting it back restores that key.
    No effective default is copied in its place.
  - *In the line client: Your own,* where the project has a home repository, as `NewChat`
    reads it (`chat/README.md`, 2): "Describe how you want a kind of
    work to run. A chat in its own copy of REPOSITORY writes its files,
    shows you the way, and offers the change for you to land.",
    REPOSITORY its OWNER/NAME as `NewChat` names it. "Describe a way"
    opens `NewChat` with its composer holding "Help me add a way of
    working to .temper/, and show it to me before it lands. Here is how
    I want work to run: ", the caret at its end; the person finishes the
    words and sends them. The words and the project are held until
    `NewChat` opens for that project, then written into its composer,
    replacing what it held, and nothing is sent; another page opening
    first drops them (`chat/README.md`, 2, *Words from How work runs*).
    With no home repository, or one not read yet, the section isn't
    drawn and Change isn't offered: nothing can start a chat there.
    Ask temper's template in `me` decides neither act, and Ask temper
    has none here. Once the chat's change lands, the `ways` watch moves
    and the way is listed as any other.
  - *In the line client: From the gallery:* "ways shipped with temper; each can be changed
    after". Show `gallery` in its order excluding already offered
    entries. Name and line come from the row. A built way has "Add",
    which appends its name to the batch's offer (the engine composes the
    files); its gallery row says "Added" while the pick is pending.
    The other entries have words, no act: "sets defaults", "sets the
    floor", "a standing role's grant", or the held entry's `needs`.
  - *In the line client: The batch:* removals, additions and order live on this page only.
    Each edit asks `WaysBatch`. After it answers, show the matching rows
    and paths, a way's faults under its row and the batch's faults under
    the foot. The preview does not write. The foot's note is "Nothing
    is written to REPOSITORY until you add, change or remove a way.
    Then temper writes it all as one change, which you read before it
    lands." when clean of edits. When edited, name the changes ("land
    removed; hotfix added.") then "temper writes it as one change to
    REPOSITORY, which you read before it lands.".
  - *In the line client: The foot's acts:* "Later" drops the batch and
    returns Home. With no edits, "Keep these" sends
    `Dismiss { ways(project) }` and goes Home
    on success. A refusal says "temper couldn't keep that. Try again."
    on this page. The line client offers Later and Keep these only once
    the ways and dismissal reads say there is no own `ways.toml`, no live
    batch write, and no kept choice for this project. A refusal or end of
    the dismissals read says there is no kept choice; an unavailable ways
    watch leaves these acts out. None of these facts affects To begin.
    With edits, "Review the change" sends the exact last
    drawn batch with `WriteWays`, disabled until that batch answers
    completely and without faults. An older preview or a no-longer
    editable watch cannot authorise the write. Match the answer to the
    project and request key, showing that the write is pending, then
    Review the change linking to the opened task, the confirmed branch
    and how to land it, the refusal with its faults and count past, or
    that the answer is unknown (`../../domain/forge/change/written.md`,
    sections 2 and 4). When the watch names a live written change, name
    it and offer "Review the change" to its task, independent of the
    keyed answer. The watch does not prove a pending write succeeded.
  - *What reaches you,* the project's classes as `.temper/` gives them,
    the `ways` document's `classes` (`../forge/records.md`), in words
    (`../../draft/surfaces.md`, section 7; `../../draft/autonomy-dial.md`,
    6; `../../domain/forge/attention.md`, 6), read only, with the
    person's dial (*Its rows,* below). "What reaches you", on a project's
    Needs you under Decided for you (`home-decisions.md`, 1), opens How work
    runs with this section's heading focused. The browser brings the heading
    into view instead of scrolling to the top on that navigation. `Address`
    holds no anchor, and the page takes the request from `Pages` once. A section "What reaches you", at its head's
    right, small and muted, "on PROJECT", or "on PROJECT; each project has
    its own" while `me` lists two projects or more. Under its head, once
    the `ways` document gives the classes, its columns side by side, a
    box each, in this order;
    each opens with its chip, its words and who acts' mark as the path
    draws it (`chat/conversation.md`, 3), then a line a subject, then a small muted line:
    - "Agents decide, then tell you", an agent's star: the subjects at
      `decide`; "Listed in Decided for you for 24 hours, to overturn. On
      hands-on, they ask you.";
    - "Asks you", a person's ring: the subjects that ask whatever the
      dial, then those a hands-off dial decides; then what the dial
      changes: "On hands-off, they are decided with the recommended
      choice and listed." where a hands-off dial decides every one, "They
      ask whatever your dial." where it decides none, and otherwise "On
      hands-off, all but OBJECTS are decided with the recommended choice
      and listed.", OBJECTS those that ask whatever the dial, each its
      object (`needs-you.md`, 1, *A subject's object*), joined by ", ";
    - "Always waits for you", a person's ring: the fixed kinds, in the
      kit's order (`Kind::ALL`); "Whatever your dial."

    A subject's line is its words: `wording` "wording and names inside a
    spec", `retry` "retrying or splitting a task", `implementation`
    "implementation choices a spec leaves open", `tests` "test-only
    changes", `dependency` "a new dependency", `departure` "a departure
    from a landed design", `findings` "starting work on findings: a goal
    for them, the backlog or a hand-off"
    (`../../draft/home-for-a-person.md`, 5), a set "a change to NAME", its `name`; `money`
    "money past a budget", `irreversible` "what can’t be undone: rewriting
    history, a force-push, deleting unlanded work", `rules` "changes to
    this page", `other` "anything an agent can’t place"; an item with
    words, its subject's line then " under “WORDS”". Within a column the
    subjects stand in the settings order, the proposal card's (*The card
    in a chat,* below): the movable kinds in the kit's order, each at its
    own item's class, or asking whatever the dial with none; then the
    table's items with words and every item of a set, in the table's
    order; then each set with no item of its own, which asks whatever
    the dial. So each subject has one line, in one column, and a column with
    no line isn't drawn; with no Decide class, there is no "Agents decide,
    then tell you" column. Under the columns, small and muted, "Written in
    .temper/ways.toml; a change there changes it.", naming the file to
    change. Until the `ways` document is delivered with its classes, and
    after its watch is refused or ended, the section holds its head and
    its rows alone. Then its row, "Your dial" (*Its rows,* below). The section has
    no control of the classes: they change by a change to `.temper/`,
    reviewed as code, as a chat in its own copy makes one (*Your own*). The
    columns draw the table as it is written, never shifted by the dial:
    the dial is its own row.
  - *Rules by path,* while the `ways` read gives a row of them
    (`../../draft/surfaces.md`, section 7; `../../draft/what-reaches-you.md`,
    section 7): a section "Rules by path", at its head's right "+ A rule"
    where the project has a home repository as `NewChat` reads it, which
    opens `NewChat` with "Help me change the project's landing rules in
    .temper/landing.toml.", held and written as "Describe a way"'s words
    are (*Your own*), nothing sent, since a project's rules are its
    `.temper/`'s and change by a landing (`../../draft/project-as-code.md`,
    8); Ask temper's template in `me` decides nothing here; then a table,
    its rows the read's `rules` (`../../domain/forge/change/branch-path.md`,
    *Rules by path*), in order, under a header row "Paths", "Review",
    "Sign-off" and "Lands", "Review" left out where no row has one. A
    row's paths in the code face; its review in words; its sign-off a
    chip in a person's ring, as What reaches you's are, its words the
    row's; an empty review or sign-off "–", muted; its lands in words.
    Under the table the read's `note`, small and muted, where it has one.
    The rows' words are the read's, never composed here. On a phone the
    table keeps its columns and scrolls across within the column. Until
    the read answers, once its watch has ended and while it gives no row,
    the section isn't drawn.
  - *What follows a landing,* the project's follows and its tiers after
    landing (`../../draft/surfaces.md`, section 7;
    `../../domain/forge/follows.md`, sections 2 and 7;
    `../../domain/after-landing-runs.md`, section 1, and `../../domain/after-landing.md`, section 7), after What reaches
    you and after Rules by path once it is drawn: a section "What follows a
    landing", at its head's right, small and muted, "code triggers, agents
    judge"; under it its boxes side by side, a box a follow, then the
    tiers' box, each its title, its words, small, and its chips, a chip
    who acts' mark and its words, as What reaches you's chips are, code's
    mark the path's (`chat/conversation.md`, 3):
    - *A follow,* each of the forge's `follows` document's, in its order
      (`../../domain/forge/follows.md`, section 7): the title "TARGET
      follows SOURCE", the repositories as the document names them; the
      words "Each landing on SOURCE's BRANCH that touches PATHS makes a
      change in TARGET's TBRANCH, owned by OWNER.", the branches as the
      document names them, PATHS the follow's paths joined by ", " and a
      last " or ", and " that touches PATHS" left out where it names
      none; then "Each waits for OWNER's word." under `start` `owner`, or
      "Each starts once the one before it has landed." under `code`; then
      "Its check: WORKFLOW.", its check's workflow. OWNER is the owner's
      name among the project's members, else their login, as Team names a
      person (`team.md`, 1), and "you" and "your word" where the owner is
      the reader; for a standing role, its owner's `task`, the role's
      name as Team's Standing roles names it, its task's title from the
      roles' watch (`team.md`, 1), else "task N"; where the members
      aren't read or don't hold the owner, ", owned by OWNER" is left out
      and the start's sentence says "its owner's word". Then a line, small and muted, "LAG · PARITY", as
      `temper ctl follow list` words them (`../../domain/forge/follows.md`,
      section 7; the client's `forge::follows`): "caught up" or "K
      behind", then "check passes at AFTER12", "K failing at AFTER12",
      "many failing at AFTER12" or "no check yet"; and where the follow
      is stopped, "Stopped: WORDS." under it, its words as the document
      gives them. Its chips: "code hears the landing", code's mark; "an
      agent ports", an agent's star; "code checks", code's mark.
    - *The tiers,* while the path the project runs, the current way's or,
      where it runs none, the `ways` read's `own`, holds a stop that opens a
      tier and verifies what landed (`../../domain/forge/change/branch-path.md`;
      the path's `verify` stops): the title "Tiers on BRANCH", BRANCH the
      path's branch; the words "Code runs each after landings on BRANCH:
      TIERS. A red reaches the goals whose changes landed in it, and their
      agents repair it.", TIERS each such stop's tier, in the path's order,
      by its card's name, then " (WORDS)" where its card says what it
      checks ("Checks"), joined by "; "; its chips: "code runs", code's
      mark; "an agent repairs", an agent's star.

    Until the `follows` document answers, and once its watch has ended or
    been refused, no follow's box is drawn; until the `ways` read answers,
    no tiers' box. A section with no box isn't drawn. Nothing in it is a
    control: a follow changes by a proposal of kind 12, or by its owner's
    acts in `temper ctl` (`../../domain/forge/follows.md`, section 5).
  - *Gates and tiers from files,* the `ways` panel's `files`
    (`../forge/records.md`, *A project's ways*;
    `../../domain/landing-settings.md`, 1.4), after What follows a
    landing: a section "Gates and tiers from files", at its head's right,
    small and muted, "a landing changes them, an owner signs"; a row a
    `RepositoryFile`, in order: its `name` in the code face, then its
    words: "Its gates and tiers come from .temper/ci.toml at C12." where
    `taken` names a file, C12 its commit's first twelve hex digits, else
    "Its gates and tiers come from its settings."; then, small and muted,
    "C12 isn't taken: it doesn't read under this start's limits." where
    `stored` holds a file other than `taken`'s
    (`../../domain/landing-settings.md`, 1.4), and "A read at C12 was
    refused: WORDS. The last good one
    holds." where it has `refused`, its commit's, or "A read was
    refused" where that has none; and "C12 isn't taken at this start:
    WORDS." where it has `not_taken`, in place of its waiting line, C12
    and WORDS the `not_taken`'s. The rows' values are the gates and
    tiers the path above draws. No row, no section; until the `ways`
    read answers, none. Nothing in it is a control: the file changes by
    a landing.
  - *Roles,* every agent the project's work runs
    (`../../draft/surfaces.md`, section 7): a section "Roles", at its head's
    right, small and muted, "every agent PROJECT runs"; a row a role of
    the view `roles` (`chat/conversation.md`, 3; `../../domain/forge/change/branch-path.md`, *The project's
    roles*), in its order: a disclosure (`confirm.rs`' and the frame's
    kind) whose summary is the role's `name`, its `who` in small muted
    words, when it runs and what it does as the view says them ("For
    each chat: talks with you and asks for the changes"), and at its
    right its "Model" fact's value; opened, its "Can"
    and "Asked to" facts as terms, then "Read its instructions ›", a link
    to the role's page, `Role { project, charter }` (`README.md`). Every row
    closed as the page opens. The page reads the view as the role's page
    reads `charter N`: once as How work runs opens, again when the
    session's `settings` watch names a newer revision; until it answers,
    or where it is refused or `not_drawn`, the section isn't drawn. What
    a role does is its charter's words
    (`../../protocol/configuration/settings-kinds.md`, 1, kind 9), or its
    instructions' first sentence where none are kept, which the root
    puts in `who`: the page draws `who` as it comes and composes
    nothing.
  - *Budgets,* while one is set (`../../draft/surfaces.md`, sections 7 and
    12): each of the project's standing roles' budget per period
    (`../../domain/agent/standing.md`, section 5; jig's
    `domain/tasks/standing.md`, section 4), then what a goal is given when
    it starts. A section "Budgets", at its head's right, small and muted,
    the project's open period as the project's document gives it (its
    `current_period`, jig's `client/domain/contract/documents.md`, 1):
    "a week" where its `next` is seven days after its `began`, else "each
    period"; then " · renews DAY" where `next` is known, DAY the day of the
    week `next` falls on in the reader's time, as the client says a day
    ("Tuesday"); nothing at its right while the document isn't read or
    holds no open period. Then its rows:
    - *a standing role's,* for each live task of the project labelled 3
      (`../../domain/agent/standing.md`, section 2), in number order, at
      most the watch's window: its title, its spec's first line as jig's
      chip gives it; in small type "a standing role · N left", N what its
      budget has left (`left`); and at its right its budget, the amount it
      was made with or an amendment set (`numbers.budget`), a whole number
      as the Goals row says one;
    No unit follows a figure: the deployment's unit has no word yet (jig's
    `domain/authority.md`, section 12).

  A row is a label, small words and a control at its right, a phone
  stacking them. On a phone the path runs down the page, as on Ask
  temper's page (`chat/conversation.md`, 3, *Its layout*). Nothing disabled is drawn: a
  mechanism not built has no row until it is.
- **Its parts** are one pure function, `pages::how::parts`, of the facts
  `pages::how::facts` gathers (the home repository as `NewChat` reads it, the `ways`
  read's state, rules by path and classes, `me` listing two projects or more, the project's
  open period from its document, and its live standing roles), which the
  web and the terminal share (`../../draft/surfaces.md`, section 12): the
  path section's state, What reaches you's columns and its head's words,
  whether Rules by path is drawn and with "+ A rule" and its "Review"
  column, Roles' state, and
  Budgets' head and rows. What reaches you's lines are a second pure function,
  `pages::how::reaches`, of the project's table: its three columns, each
  subject placed once (*What reaches you,* above). What follows a
  landing's boxes are a third, `pages::how::follows`, of the `follows`
  document as read, the path the project runs, the project's members and
  the reader: a box a follow, in the document's order, then the tiers'
  box, or none (*What follows a landing,* above).
- **Its rows:**
  - *What reaches you's row,* under its columns, a `.setting`; a
    project's questions always go up, so no row chooses where
    (`../../draft/project-as-code.md`, 3):
    - "Your dial" (`../../draft/autonomy-dial.md`, 4 and 6;
      `../../domain/forge/attention.md`, 4), a select, live, small
      In the browser its detail is "Yours alone on PROJECT. Hands-on asks
      you first; hands-off decides and tells you; as set follows the
      project's ways. What can't be undone always waits for you." In the
      line client: "Yours alone on PROJECT. Hands-on asks you what agents would
      decide; hands-off decides what would ask you, but for what asks
      whatever your dial.", its three choices in the dial's order:
      "Hands-on" (`hands_on`), "As set" (`as_set`) and "Hands-off"
      (`hands_off`), the person's row's position selected, "As set" with
      no row. Drawn once the `dial` document is delivered
      (`../forge/records.md`, 6), not while it is unread, refused or
      ended. A choice writes through `SetDial`, the select disabled while
      its request is out; answered, the toast "Your dial on PROJECT is
      hands-off.", its position's words; refused or unknown, "Your dial
      didn’t change. Try again.", the select back at the row's. One pure
      function, `pages::how::dial`, of the document and the project, gives
      the selected choice, which the web and the terminal share.
- **What the client holds:** jig's `settings` watch, for the session, as the
  `dismissed` and `forges` watches are held, Home reading the same one;
  the tab reads no setting of its own through the forge. The
  `ways` document's `classes` decode to the kit's table
  (`temper-protocol-reaches`, `classes_from`), which `Classes::check`
  refuses as a lasting refusal. Until first read, or after a lasting refusal, Goals and Changes
  hide none of Work's filters (`work.md`, 1, *Its filters*).
  How work runs also holds, while it is open: the forge's `follows`
  document of the project (`../../domain/forge/follows.md`, section 7;
  `forge::follows::watch`), watched as the `ways` read is and dropped on
  leaving; and a watch of the project's live standing roles, jig's task
  query of the project's tasks labelled 3 in number order within the
  client's window of rows (jig's `client/domain/contract/reads.md`, 1.1),
  as Chats and Goals watch theirs, dropped on leaving. Its members and
  open period are the project's document that every project page reads
  (`team.md`, 1; jig's `Read::Project`), read again on each `me`
  delivery; How work runs reads no other copy of it.
- **Its acts** send no `ChangeSettings`: the ways' edits go as their
  batch (*Edits*), the dial through `SetDial`, and "Describe a way",
  "Change" and "+ A rule" open a chat in the project's own copy, whose
  change lands (`../../draft/project-as-code.md`, 8).
- **The line client:** each way's row and line, with "Change" and "Describe a
  way" as the page's other acts, then the switches as checks, the selects as selects, a disabled
  one marked so; What reaches you's columns one after another, each its chip's
  words, its lines and its small line; What follows a landing's boxes one
  after another, each its title, its words, its lines and its chips'
  words; it all prints.
- **What `.temper/` changes:** its classes change What reaches you's
  columns through the `ways` document, and its catalogue gives the ways above.
  Home's "Show goals" and "See the settings" and Needs you's "What reaches
  you" open the tab, `Address` having no anchors.

## 2. Open questions

- **Editing a way's text in the batch:** Change goes to a chat in its own
  copy, which writes the way's file and offers its own change. Text in
  the pending batch waits for a later design.

- **What reaches you after landing** (`settings.md`, 2, *What reaches you*): temper/ui compares main with the section of the whole story's
  `web/whole-story/how.html`, `pair/how.html` and `team/how.html`, through
  `../web/gallery.md`, 2's `how-reaches`, `night-how-reaches`, `how` and
  `how-approve`, at 1440, 1000 and 390 px, by day and by night, the
  agent's star and the person's ring on the chips; and walks on a box a
  landing that changes `.temper/ways.toml`'s classes, its subject moving
  from "Asks you" to "Agents decide, then tell you", and the "What reaches
  you" link bringing the section into view; the dial's select, which no mockup
  draws (`../../draft/autonomy-dial.md`, 6), drawn as a select is.
  Owner: temper/ui. Default: each difference a finding filed
  back as a repair.
- **What follows a landing and Budgets after landing** (`settings.md`, 2, *What follows a
  landing* and *Budgets*): temper/ui compares main with those sections of
  the whole story's `web/whole-story/how.html`, through `../web/gallery.md`,
  2's `how-follows` and `night-how-follows`, at 1440, 1000 and 390 px, by
  day and by night, code's mark on the chips beside the agent's star; and
  walks on a box a follow's box on the target project's How work runs, its
  lag rising with a source landing and back to "caught up" once its change
  lands, and a standing role's row once a landing of its file has made
  one. Owner: temper/ui. Default: each difference a finding filed back as
  a repair.
- **How work runs' fuller page** (`settings.md`, 2, *Later: the fuller page*): roles as settings, ways to
  start work, rules, running work and history on the page; `Proposal { proposal
  }`; and the card's "Review", with the grouping of what temper enforces and what
  agents follow that the mock's `.proposal-split` draws. Default: the page's parts
  and the card alone.
- **How work runs' later parts** (`../../draft/surfaces.md`, sections 7 and 12;
  `../../draft/whole-story.execution.md`, section 3):
  "History · N changes" once a page lists the settings' revisions
  (*Later: the fuller page*); the next step suggested
  when the facts earn it; and the project's repositories at the page's foot
  rather than its frame's second tab. Default: none of them is drawn until it
  is built, and Repositories stays the second tab.
- **How many goals take a way** (`settings.md`, 2): " Used by N." and " Used by none yet."
  need a goal's template, and jig's `TaskLine`, what a client is given of a goal,
  records none. Default: the sentence is left out.

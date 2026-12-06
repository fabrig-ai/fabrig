# What Needs you keeps

This document holds what the client keeps, split from [`needs-you.md`](needs-you.md).

## 1. What the client keeps

- **What the client keeps** of what needs the person: in `Pages`, not on
  a page, for this session, gone on reload or on sign-out, none of it a
  stored record, and at most 64 each of the cards marked later, the answered
  lines and the refused answers, the oldest going first, a line still held
  never:
  - *The needs' rows,* `Inbox::rows`, beside its cards. On Home they are
    the need rows of the project's needs watch (*The project's needs*,
    below), as last delivered, each with its card and its need part: Home
    reads no needs page, and its needs are never cut, their count the
    watch's needs total, exact. Until that watch is delivered the needs are
    not known; one refused or ended is no answer, the rows standing as
    last delivered. Each row brings its card; a card left off its row
    (jig's `client/domain/contract/cards.md`, 3) is read by its object's
    read, once while its row shows, and a cut text read whole as *Whole*
    says (`needs-you.md`, 1), once while its card shows; every such read a
    delivery asks goes in one exchange, and no task is read for a from
    line (`../forge/parts.md`, 5). Elsewhere, *Needs you*'s rows are every row of the
    needs' groups its address selects, read a page at a time through to
    the last (jig's `domain/people/README.md`, section 5, *Bounded*), at
    most 64, in the inbox's order, oldest first. A filtered address reads
    its needs' pages with `Read::Inbox`, each answer's `after` read on at
    once until none; the unfiltered address takes the watched document's
    window and, where its needs run past it (its `next` set and no update
    in the window), reads the needs as a filtered address does, from the
    first page. Each refresh reads them again; the rows read before, and
    whether they were cut, stand until the new read's last page has
    answered with its value, so no count falls back or gains a "+" while
    it reads (`README.md`'s opening: a page redraws from whole answers
    alone). The read is *cut* where its list is: if rows remain in the
    last page or another page follows when it stops at 64 rows, or if a
    page says `cut` (jig's `InboxPage::cut`); `Inbox::cut`'s needs' half says so, and
    nothing else sets it. A page that answers without its value (busy,
    unreachable, refused, past the client's reads, its watch ended) is no
    answer: the read stops there, and the rows, their cards and their cut
    stand as the last whole read left them. Before any read has answered
    whole the needs are not known, and nothing a read has answered so far
    is counted: Home's headline says the project's name (`home.md`, 1),
    and no "N+" stands for a read that stopped. A read that ends
    transiently, busy, unreachable or past the client's reads, is asked
    again from its first page while the page is open, waiting one second,
    doubling to at most thirty, as a conversation's activity reads are
    (`README.md`'s opening; `pages::activity::Asking`), the wait back to
    one second once a read answers whole; a refused or ended one waits for
    the next refresh. The rows are what is counted; cards are read for
    the first of them in the inbox's order, as many as the needs' share
    of `card_capacity` (half, the updates' window holding the rest), and,
    on *Needs you*, for the open one (`needs-you.md`, 1, **Needs you**), which takes the
    place of the last of them. A row whose card is not read has no
    severity and concerns no findings (`home.md`, 1, **Findings, drawn**,
    *Counted*).
  - *Later,* the cards marked later. *The open cards* are the needs'
    rows, each with its card where it is read, less those answered, with the approvals
    (`needs-you.md`, 1, *An approval*) and the findings the person holds (`needs-you.md`, 1, *A finding
    that is the person's*), in one order, `findings::Session::all`'s, which
    Home, Home on All projects and this page share
    (`../../draft/home-for-a-person.md`, 3): those marked later last; before
    them, a card about findings by its highest severity, high first, then
    medium, then low, any other card with high's; within each, as before,
    the oldest first, the findings joining the inbox's cards and the
    approvals by when they were filed. A card's severity is
    `findings::Need::severity` (`home.md`, 1, **Findings, drawn**,
    *Counted*): a group's card (`needs-you.md`, 1, *A group of findings*) is about
    findings, ranked by its highest and placed by when it was asked. So a medium finding filed an hour ago comes after a
    question asked a minute ago, and before a low finding filed a day
    ago. The head's "oldest first" stays: within a severity, it holds.
    Their count, which Home's headline and head, Home on All projects'
    headline, this page's intro and head and the terminal's "Needs you N"
    say, is every open card: each open need once, its card read or not,
    as `me` counts its needs, with the approvals and the findings the
    person holds; "N+" only where the needs' rows, `approvals` or the
    findings' read is cut, never because fewer cards are read than rows,
    nor because a read ended without its value. Every place that says it
    (Home's headline and head, this page's intro and head, the rail's count
    on the page, below) takes it from the one `findings::Session::counted`,
    so two of them never say two counts of the same needs.
  - *Answered,* a bounded list: each card's object or finding, project,
    title, label and when. The label is the choice's words, `Replied: “…”`
    (its words cut at 57 characters plus "…" past 60), or "Backlog".
    A line shows on
    *Needs you* for 10 minutes and on Home for 2, and an answered card
    leaves the open ones at once.
  - *At,* the browser's open need is its address's (`../web/addresses.md`,
    1). The list selects none. Resolve a detail in the list's open rows
    (*The open cards*), from the same bounded reads. Wait for the relevant
    delivery rather than treating an incomplete or refused read as absence.
    A matched unread inbox row reads its card by the same bounded open
    read as before. When a complete delivery shows the key no longer open,
    replace the detail entry with its filtered list. Do not select another
    need on that task. Leaving a detail closes its open reply as before.
    With a detail open, a held answer (a choice, a reply, a finding's
    Backlog) replaces that entry with the next need in list order before
    the held answer, or with the filtered list after the last. Undo opens
    nothing. An immediate act (Accept, Release and the others below) leaves
    the address until a delivery shows the card has left. The terminal's
    in-place opening and advancement are unchanged.
  - *The held send.* jig has no retraction, so a choice or a reply is
    held in the client for 5 seconds, a deadline of the domain's as
    `next_deadline` has. The card moves to answered at once, with the
    toast "Answered: LABEL" and its "Undo". Undo restores the card, a
    reply's words with it, unseen until the form opens, and sends
    nothing. At 5 seconds the `Answer` goes, its words the choice's
    or the reply's; after that its line shows no "Undo". A refused answer
    puts the card back with the refusal's words on it, as does an answer
    the engine did not keep, and says so where the person is looking
    (*A refused answer*, below). A tab closed inside the 5 seconds sends
    nothing and the question stays open. A finding's "Backlog" is held
    the same way, in the same list and deadline (`home-findings.md`, 1,
    *A finding's own card*): its card leaves the open ones at once, with
    the toast "Answered: Backlog" and its "Undo", and its answered line
    is the finding's title, as text, then "Backlog". Undo restores the
    card and sends nothing. At 5 seconds its `TriageFinding` goes, and a
    refusal, or an outcome the card can't confirm, puts the card back as
    a finding's send does. Accept, Reject, Release, Leave it, Take and
    Hand back send at once, as do a finding's Hand on, Route to a goal
    and Drop with reason, with no Undo and no answered line.
  - *A press stays under the finger.* When the inbox's document changes,
    a card still in it keeps the page it shows until its new read answers,
    and keeps it if that read fails. At a filtered address the cards stay
    as they are until the section reads have answered, a section whose read
    failed keeping its own. So a choice on the page stays pressable, in the
    same element, through the read: nothing a change of the inbox does draws
    a card without its choices, or takes one away, but the card leaving the
    rows. A press of a drawn choice that a bound refuses (its words, or 64
    answers already held) moves nothing and says so, in the toast "That
    answer wasn't sent. Press it again.": an answer never goes unsent with
    nothing shown. A person task's own report bound (its contract's
    `words`, read from the task its card holds, so that a question stored
    with a one-byte bound reads so too) bounds what its card sends:
    - *A choice* whose words are longer moves nothing, holds nothing and
      sends nothing: its card says the limit as the engine's refusal
      would, "Limit reached: words are at most N bytes", N that bound
      (*A refused answer*, *Its words*), with no toast, and its reply
      stays open, the terminal inbox's "Answer in words" unfolded.
    - *A reply* is counted against the lesser of that bound and the
      person's own words bound: past it, its excess is drawn and "Send"
      moves nothing, as past the person's bound alone.
  - *A refused answer,* the request of 2026-12-01: an answer put back as
    *The held send* says, refused, lost or not kept, is said:
    - *When it comes back,* in the toast "Not answered: “TITLE”.
      REFUSAL", whatever page shows, the browser's and the terminal's
      alike: TITLE the answered line's, cut at 57 characters plus "…"
      past 60, and REFUSAL its words (*Its words*). It replaces the
      toast standing, as a newer one does; the answered lines keep their
      "Undo".
    - *On its card,* REFUSAL, from then until the person's next answer
      on that card is held, it is marked later, or a newer refusal of it
      replaces it, wherever the card shows: above the open card's
      choices; after a closed row's SHORT; under Home's first need's
      question and after a Home line's text; under the terminal inbox's
      card (`needs-you-terminal.md`, 1, **A question**). Opening or
      reading the card leaves it.
    - *Its words* are the shared view's, which the TUI's foot reads too
      (`../tui/pages/chat.md`, 2): jig's words for its refusal, a limit
      naming its bound as ctl does, "Limit reached: words are at most N
      bytes", N jig's `Limit::Words`'s own `limit`, or, for a person
      task's answer refused as past its contract (`Limit::Admission` of
      `AdmissionLimit::Contract`), the task's report bound its card
      holds; a lost answer "It is not known whether this answer
      arrived."; one never sent "This answer was not sent.". No outcome
      a card is put back with draws nothing.
  - *The toast,* one at a time, 4.5 seconds (5 for Backlog, until the
    send), with one optional act; drawn
    with the status role at the end of the frame, in a region named "Notices"
    (skein's `ui/README.md`, 12: a page's child is a landmark) that has
    no look of its own, in the mock's `.toast`:
    fixed, centred, bottom 28 (88 on a phone), an ink ground.
  - *The rail's count:* one standing `inbox` watch while a project's
    frame shows, the rail being what reads it, so that a client on no
    project's page asks nothing more; its needs' rows counted by the open
    project, less those answered, a row counting in each project it shows in
    (jig's `client/domain/contract/documents.md`, 1: `shows_in`), so that a proposal of
    settings counts in the projects it belongs to, and for one of the
    deployment's in each the person owns; "N+" where its needs run past its
    window, its `next` set and no update in the window, as the unfiltered
    address reads it (*The needs' rows*), never because updates run past
    it; and no count before it is delivered. A card marked later still
    counts. The open project's rows of `approvals` add to it, "N+" where
    that document is cut too. On a page whose inbox is filtered by the open
    project alone and known (Home, a project's *Needs you*), the rail says
    that page's count, `findings::Session::counted`'s, the number and "+"
    the page's head says, so the rail and the page never disagree.
    On a page across projects (`../view-navigation.md`, 1, *All projects*) it counts
    what *Needs you* across them shows: each of the needs' rows once,
    whatever projects it shows in, less those answered, and every row of
    `approvals`, "N+" where either document is cut; so it is never the sum
    of the projects' counts, which counts a row of several projects in each.
    `me`'s `needs_total`, with every row of `approvals` added, is shown
    nowhere outside a project: the top bar offers no navigation (`../view.md`, 1).
    For one project, this count is one function of the root,
    `rail::count(root, project)`, which `rail::facts` calls on a page of
    one project and both views show (`../../draft/shared-layer.md`, 5.1):
    the browser's rail and its phone tab; the TUI's Needs you tab, its
    quiet line, its `/project` list, Needs you's line of other projects
    and its empty list's sentence (`../tui/pages/launchpad.md`, 2 and 5).
    So no two places say two counts of one project's needs at once. For a
    project no page of it shows, it is the standing watch's count above.
    Across projects the count stays the rail's own, in `rail::facts`.
  - *The project's needs* (`../../draft/steady-pages.md`, section 4): one
    watch of `inbox` by project (jig's `client/domain/contract/cards.md`,
    2), its window the client's rows and its parts the need part alone
    (`../forge/parts.md`, 2), held by `Pages` while a page of that project
    that draws its needs is open, Home and Work under each of its
    filters, and kept from one to the next while its project does, as a
    `decided` watch is (`home-decisions.md`, 1); counted in the client's
    `watches`. Its rows carry their cards and need parts, and its
    `selection` names each row's goals. Home's needs (*The needs' rows*)
    and Work's needs' selection (`work.md`, 1, *Goals*) are its, so neither
    reads the inbox again as it moves. The rail keeps its party-wide watch
    for its count (*The rail's count*). *Needs you*'s addresses keep their
    reads (*The needs' rows*), since its list runs past any one window.
  - *The approvals,* the forge side's watch of the subject `approvals` (`../forge/records.md`),
    held for the session as `dismissed` is, from when `me` is first delivered
    while the link is live: a watch refused or ended is kept as such, with no
    rows, and not opened again until the next sign-in.

## 2. Open questions

- **Later and the answered lines, kept** (`needs-you.md`, 1, *What the client keeps*; the
  request of 2026-11-05 for *Needs you* decides session order and no store
  record): a card marked later, or a line answered, surviving a reload or
  reaching another device, which takes a stored record. Default: this
  session's alone.
- **A goal hearing a choice, as a story** (`needs-you.md`, 1, *What the client keeps*;
  `../../domain/agent/agents.md`, 2): that request asks one live walk of a scripted goal
  asking in the line form, a person pressing its recommended choice on Home and
  the goal hearing those words, whose scripts are throwaway. No world keeps it:
  the parser, the stock sentence, the session and the view each hold their own
  side. Default: those tests.

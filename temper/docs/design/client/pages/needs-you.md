# Needs you

## 1. The page

### 1.2 The browser's cards

- **Needs you** is a browser list in Work's column and look (`work.md`,
  1; `tasks.md`, 2). The address selects its filter, across projects by
  default (`../web/addresses.md`, 1). No filter menus, new-chat act or
  Updates; marking Seen is unchanged. The list waits for the inbox's
  whole answer and keeps what it said through a refresh
  (`needs-you-state.md`, 1).
  - *Its intro:* Work's kicker "PROJECT · Needs you" or "All projects ·
    Needs you" with no project filter, and Work's headline. Its sentence
    counts open needs as Home does and adds "One was decided for you." or
    "N were decided for you." when decisions show, words through nine and
    digits after. *Done,* with no needs, says "Nothing needs you." and
    adds Work's landing line: "Every question is answered. Work carries
    on; Home tells you what changed."
  - *Its head:* Work's section head (`temper-work-section-head`) has an
    uppercase section title and a muted note or link at its right. The
    open list's "Needs you · N" gives N in signal ink, "N+" when cut,
    and "oldest first" at the right. *Answered* has "Home" at its right,
    *Decided for you* has "What reaches you" only on a project's list
    (`home-decisions.md`, 1), and *Tell temper* has "feedback becomes a
    finding" (`needs-you-tell.md`, 1).
  - *One line per need:* every open need, read or unread, is a link to
    its detail with the list's filter. Keep the existing order and count
    (`needs-you-state.md`, 1, *The open cards*). As on Tasks, use a 7 px
    dot in `--gf-signal` and a muted 12 px mono kind on the 94 px track:
    "question", "proposal", "stuck", "person task", "approval", "funds",
    or "finding". The middle has its SHORT at 14 px in ink, whole up to
    70% of the cell, and "in TITLE" at 13 px muted, cut first. TITLE is
    the nearest goal, else milestone, else chat or asking task; lead
    with "PROJECT ›" across projects. An unread row's title is its own
    task link's title, muted, or "TN" when no title is known. In these
    lines and in the cards, including the terminal's inbox, a task's
    title is jig's one title, a renamed chat's name; keep the
    card's own words (`shared-behaviour.md`, 1, *A task's title on a
    line*). Keep the row's known kind, origin and age without waiting
    for its card. The 64 px right track
    has the right-aligned muted 12 px mono age in Tasks' short form
    ("48 min", "3 h"); append "Overdue" in signal ink when the row's
    overdue bound has passed. As on Tasks, give the list −8 px inline
    margins and each row 8 px inline padding. The rule and the whole-row
    hover fill (`--gf-home-row-hover`, by theme) extend into that gutter;
    the words stay aligned with the section head. Do not underline the
    title on hover. Keep the keyboard focus ring. Pad rows 7 px vertically,
    12 px at 760 px or narrower. Give the link the untruncated question in
    its accessible name. An unread card opens by a bounded read
    (`needs-you-state.md`, 1).
  - *A need's page:* the same Work column and frame, not an overlay and
    with no dimming, scroll lock or close button. The filter's kicker is
    a link back to its list. It names no shortcut: the page is neither a
    dialog nor a form, so Escape is not its to name
    (`skein/docs/design/ui/README.md`, 6.1 and 12); a confirmation keeps
    its own Escape in its dialog. The need sits in a `--gf-surface` box with
    a 1 px `--gf-line` border, 14 px radius, 22px 26px 18px padding and
    16 px between parts. Its shadow is `0 1px 2px rgba(0,0,0,.04),
    0 10px 28px rgba(0,0,0,.07)`; at night `0 10px 28px rgba(0,0,0,.28)`.
    - *The card:* in the box, a Tasks-style head with the kind's signal
      dot and muted 12 px mono "question · Task N", omitting the task
      reference when there isn't one. At its right "‹ 2 of 5 ›", muted
      13 px, with 16 px arrows in `--gf-ink-2`, dimmed to `--gf-line-2`
      and inert at the ends. "Previous need" and "Next need" go in list
      order, never wrapping; ← and → do the same outside a field. Place
      counts the open needs plus the list's answered ones as before,
      with "+" if cut. Stepping replaces the current entry
      (`../web/addresses.md`, 1). The question is 22 px, 500, at 1.3.
    - *Its facts:* as on a task's page, two to a line, 14 px with 68 px
      muted labels. "In" across the line links project (when unfiltered),
      milestone, goal and the asking task when it is neither, joined by
      " › ". *Its milestone* and goal names come from the task lineage
      held with the card, otherwise from its bounded task read
      (`milestone.md`, 1). Home's from line still uses its need part
      (`../forge/parts.md`, 3), with no read. "Through" across the line
      links the chat by title when the question climbed to a chat that
      didn't judge it, with " · your chat, which didn't judge it"
      (*Its path*, below). "Asked" says "48 min ago, at 09:07", with
      "Overdue" in signal as on the row. "Why you" gives the reason
      (*Why it reached you*, below) without "Reached you because" or a
      coloured box, e.g. "asked of you directly".
    - After a `--gf-line` rule, the card's words as before at 15 px in
      `--gf-ink-2`, and its closed "What the agent saw" disclosure where
      present. Then its choices, the recommended one primary (first
      where none is marked) and "recommended" where the question shows
      it, the others quiet. Use 15 px, at least 42 px tall and an 8 px
      radius. Other kinds, including a group's card, use the same head
      and box and keep their own words and acts.
    - *Tell it something else,* `temper-need-tell`, on a question and a
      person task in words. With choices it is their last row, a
      disclosure, `details`, its summary "Tell it something else" in the
      choices' look (quiet, muted, 15 px), holding the textarea and
      "Send", folded at first but drawn open
      where the card holds a reply's words or its reply is open
      (`needs-you-state.md`, 1, *The held send* and *A press stays under
      the finger*), so that words written or refused stay in view; with no
      choices it is always open under the question. Its textarea is named
      "Or tell it something else", min-height 72, `--gf-line-2`, radius 8,
      `--gf-paper`, its placeholder the same words; its words are the
      card's reply, kept as a reply's are (1, *What the client keeps*),
      and go to the asker as its next message; "Send", primary and small,
      while it holds words, answers in them as a reply does. On a
      proposal, a held task or a person task other than one in words,
      "Open", quiet, to its task's or chat's page, and with no such page it
      is left out. The browser draws no "Later"; the terminal's inbox keeps
      it.
  - *On a phone*, at 760 px and under, the same list and detail appear
    in the frame. Rows show the dot, question and age with 12 px above
    and below; Answered and Decided rows show the time and question.
    The need's box has 18px 16px 14px padding and 12 px radius, the
    question is 19 px, facts are one to a line, and choices are stacked
    full width and at least 44 px tall. No phone-only top bar or pager.
  - *By its kind.* A question reads its words by their line form
    (`../../domain/agent/agents.md`, 2); words in no such form are answered by
    *Tell it something else* alone. A proposal's question line is its reason's first
    sentence, without a heading's marks, its facts and rows as `.ctx` beneath, then Accept (primary,
    with no "recommended") and Reject (plain, its reason's textarea as on
    the terminal's card), through the confirmation they have (`../root.md`, 1.6).
    A party's amendment is drawn as a task's: "Amend task N", its
    specification, and its authority before and after. Its maker's card,
    on this page and in a chat, adds Withdraw (plain), offered to the
    maker alone, as the document's acts offer it, and through its
    confirmation, "Withdraw this proposal?", which sends `Withdraw` from
    the card's key and project with no read of its own; a card whose
    read was refused offers it too, when its key names the signed-in
    party. Answered, the card leaves the rows with the entry. A stuck
    task: its kind is "stuck", and its question is why it stopped
    (*Why it's held*, below). Under the question comes its account on the
    need's own page, then the task's words and Release (primary) and
    Leave it (plain, its reason's textarea as Reject's). Its title is in
    its In fact or Home's from line, and its words are those past their
    first line (*Its title once*, below). A stuck job's card ends with the link "Its output" to its
    task's page (`task-output.md`, 6). A task held because a task it waits on failed or
    was cancelled (jig's `HoldReason::Dependency { task, how }`) says which
    and what releasing needs as its question (`../../draft/milestones.md`,
    5.3): "S6 is held: S5, which it waits on, failed. Drop or replace that
    dependency, then release it.", "was closed" for a cancelled one, and
    "ended" where the card holds no ending; each named by its id or title
    as a wait names it (`work.md`, 1, *A wait's names*), "task N" where its
    title is not held. A funds card: "S of L used." as the
    question, in the task page's money form, plain numbers, then its
    words, what a person can do, and Release and Leave it; there is no
    "Add $10". Its hold's
    words say what a person can do: accept a proposal for more budget, if one
    waits, then release it; otherwise close it and start the work again once
    their pool has room, which closing an open chat makes. A person task: its
    spec and plain acts, its title the browser detail's heading or
    Home's from line (*Its title once*, below). *A person task in words,*
    one addressed to a person with a report as its contract, as a goal
    asks the person who started it (`../../domain/agent/agents.md`, 2), reads as a
    question: its spec's words by the same line form, its kind "a
    question", its choices and *Tell it something else*. Choosing or replying
    answers it in those words, naming the revision the card showed;
    Later keeps it open. With a task as requester, its line's TITLE is
    "Task N", N its requester, a link there, since the card reads no second
    task; another requester keeps the person task's title and link.
    Its answered line's title is its own. In the inbox's filter it stays
    a person task. On the terminal's inbox, Answer sends its words with
    the shown person revision. A role's task or a contract other than a
    report keeps the ordinary person-task card.
  - *Its title once* (`../../draft/home-for-a-person.md`, 2, *Kept for
    the thing's own page*): the body doesn't repeat the title of a held,
     funds or person task where it is already named, in the detail's
     heading or facts or in Home's from line. Keep the words past their
     first line when that line is the title named, none if the rest is
     blank, and the words whole when it isn't, as a renamed task's, the
     comparison the title's and never a name's;
     a cut read keeps its cut notice. Where neither names its own title,
     as for a person task in words whose requester is another task, the
     card keeps the title in its words. One function of
    the shared parts gives those words, beside `only_title`
    (`shared-behaviour.md`, 1, *A task's words after its title*). Home's cards keep
    the rule (`home-across-projects.md`, 1, *Its cards*), and so does a closed row
    (above). *In the terminal's inbox* a card has no from line: its tag
    line names "PROJECT › TN TITLE", and its body keeps the title as its
    heading, over its words whole, left out where they are only the
    title (`shared-behaviour.md`, 1, *A task's words after its title*).
  - *Why it's held:* one short sentence for the person, shared by the
    Needs you row and page, Home's cards, the terminal inbox and Tasks'
    row and detail (`tasks.md`, 2–3). Say what happened, without the
    engine's clock, recovery instructions or execution terms. A dependency
    keeps its own question, as above; use the known title and ending, not
    a guessed one. Otherwise, give the reason from the task's hold:
    "One of its steps failed and won't be retried on its own." for a
    failed action; say that it stopped making progress, failed N times
    in a row (using its count for that failure), reached a limit, was
    stopped or paused by someone, ran past its deadline or ran out of
    budget. Say that a step may or may not have happened when its outcome
    is unknown; distinguish waiting too long, waiting for resources it
    cannot get, losing a slot, a resource changing, tasks waiting on
    each other, and a step asking for a decision. With no reason in a
    read card, say "This task is stuck." An unread row still uses its
    known title or number. Keep the existing rules for budgets off
    (`shared-behaviour.md`, 1).

    If the connector kept a reason in its own words, use its first
    clause instead. Stop at the first sentence, `; ` or line feed,
    whichever comes first; preserve terminal punctuation, capitalize an
    initial ASCII lowercase letter and otherwise add a period. If the
    words were cut within the clause, it ends in an ellipsis. An empty
    clause uses the reason as above. For example, "forge could not
    release this task's resources. Please fix the forge." says "Forge
    could not release this task's resources." Jig's generated cause,
    “Held since” and instructions are not the connector's words. Keep a
    supplied reason inside a generated account without that wrapper.

    On the need's own page, the account beneath the sentence says what
    failed, including the step's entry or system when named, and what
    Release will do or what must change before it helps. Use the existing
    Asked fact for when this began; don't repeat its time in the account.
    Keep the available evidence in the connector's own words, without
    repeating the heading or exposing an engine command as an instruction.
    For an action whose outcome is unknown, explain checking what
    happened before choosing whether to repeat it. For a failed step,
    Release lets the task continue and decide how to proceed; it does
    not promise to repeat a particular action. A funds card keeps
    "S of L used." and the guidance under *By its kind*. The technical
    account, parameters and revision stay on the task's own page
    (`task.md`, 2–3). In the terminal inbox the sentence comes after the
    title, before the task's words and the Release and Leave it acts.
  - *An approval,* a change waiting on a review on the forge: a row of the
    subject `approvals` (`../forge/records.md`), its kind "an approval", its question, context,
    size, review link and "Open" as `../forge/README.md`, 4.1 has them, the review link
    "Review on GitHub ↗" or "Review on Forgejo ↗" first and primary, one tap
    to the forge's review page (`../../draft/forge-identity.md`, section 8), and
    in the terminal's inbox "Later" too, its key
    `ObjectKey::Task` of the change, so that Later works on it as on any card.
    The open cards merge the inbox's needs and these rows in one order, with
    those marked later last and the rest ordered by severity, oldest first by
    their times within each severity, as *What the client keeps* says
    (`needs-you-state.md`, 1, *The open cards*).
    A filter by project takes the project's rows, one by goal the rows of the
    changes under that goal, one by a milestone the rows whose goal is one of
    its goals, as its `Milestone` reads them (`milestone.md`, 1), and one by kind none, since no kind of the
    inbox's is theirs. They join once the inbox has answered, and until the
    `approvals` watch has delivered there are none. On the terminal's inbox
    there are none either.
  - *A follow's owner,* a follow asking its person owner to start or skip
    a landing whose change ended without landing: a row of the
    `approvals` document's `follows` (`../forge/records.md`, 12), its kind
    "a follow", its question, context and acts as `../forge/README.md`,
    4.2 has them, no primary. It merges into the open cards as an
    approval does, with an approval's severity, its time its `since`, and
    a filter by project takes the project's rows; one by goal or
    milestone, or by kind, takes none, since a follow has no goal.
  - *A `.temper/` that isn't read,* a project running by temper's stock,
    told to its owners (`../../domain/forge/temper-dir-stock.md`, 4): a
    row of the `approvals` document's `stock`
    (`../forge/records-stock.md`, 1), its kind "the stock". Its mono line PROJECT, the project's name
    as `me` gives it, then " · the stock" and " · " and its age since
    the row's `since`, never overdue; its question and SHORT "Fix
    PROJECT's .temper/?"; its context the domain's line, ``PROJECT's
    .temper/ at C12 isn't read: WORDS; PROJECT runs by temper's stock
    until a landing fixes it.``, C12 the row's `commit` at twelve
    digits and WORDS its `words`; its one act "Open", primary, to How
    work runs, `Settings { project }`, and no "Later", since no object
    keys it. It merges and filters as a follow's owner does, and goes
    when its row does. On Home as a follow's card is; in the terminal's
    launchpad a Needs you row as an approval's is
    (`../tui/pages/launchpad.md`, 5), its mark "•", its words
    "PROJECT: SHORT".
  - *Whole,* since a person decides on these words. The engine's read of a
    person task cuts its words at `documents.text_bytes`, so a card whose words
    are cut reads the rest through `TaskText`, as a goal's page does (`goal.md`, 2), up to
    `long_text`, which bounds a task's words (`../view.md`, 4). Only the whole parses by the
    line form, so its context, "What the agent saw" and its choices draw once it
    has it all; until then the card reads as words in no such form, ending in
    `…`, answered by *Tell it something else* alone. A read that ended short is asked again at the
    inbox's next refresh. Words with more than 16 choices read as words in no such
    form, whole. A question by `message` has no such read: its words stay as the
    document has them.
  - *Cut,* what a card says while its words stay short of the whole: a person
    task's whose read ended, a `message` question's cut by the document's bound.
    Under the words, in `.ctx`: "This question is cut here." and the link "Read
    the rest", to its task's page (the requester's, for a person task in
    words), whose conversation holds them. No question is cut without it.
  - *SHORT:* a question's line or a person task in words' question; a
    proposal's reason's first sentence; a stuck task's sentence (*Why
    it's held*); a
    funds card's "S of L used"; an ordinary person task's or finding's
    title; an approval's question. Home and the terminal keep their
    existing from lines and compact forms (*Its title once*, above).
  - *Answered,* when any: Work's heading "Answered · N" with "Home"
    at its right. Each line uses the decision row's time, question and
    secondary text tracks (`home-decisions.md`, 1): the answer is the
    secondary text, and a good-colour "✓" goes at the right. Keep the
    existing times for which these lines show (`needs-you-state.md`, 1).
    "Home" goes to All Home with multiple projects, else the project's
    Home. With none open and no Answered section, keep that Home link
    after the intro.
  - *Only you* follows Answered (or Done's Home link) while an item
    shows (1.5). *Decided for you* follows it while a row shows
    (`home-decisions.md`, 1), then *Tell temper* on a project's list
    (`needs-you-tell.md`, 1).
  - *Its acts.* Choices, replies and a finding's Backlog keep the held
    send and Undo; the address advances by replacement, and after the
    last opens the list (`needs-you-state.md`, 1, *At*). A too-long answer
    stays and says so as before. The terminal inbox's "Later" still
    marks it and moves on with its toast.
   - *Why it reached you* (`../../draft/what-reaches-you.md`, section 5): the
     browser detail's "Why you" fact and Home's `temper-why` under the
     question (`home-across-projects.md`, 1, *Its cards*) come from one domain function
    every shell calls (`pages::needs::why`), its words the view's shared ones
    (`temper_client_view::shared::why`), so that the TUI's walk says it
    too (`../tui/pages/launchpad.md`, 6). By the card's kind:
    - *A chat's card,* a person task whose need part holds a `card`
      (`../forge/parts.md`, 3; `../../domain/copies/following.md`, 5):
      its asking task is the card's asker, and its reach the card's,
      read as a row's below, whatever the `decided` document holds.
    - *A question,* by `message` or a person task in words. Its asking task
      is the first node of its need's path where the need's part holds
      one (*Its path*, below), else a question's sender where that is a
      task (`from`, `Requester::Task`), else the question's own task, and
      a person task's requester where that is a task. Its row is the
      chat's asked row whose `answered` names the question's sender
      (`asker`, the path's node before the chat) and the card's question
      where its path holds a chat and one stands
      (`../../domain/copies/following.md`, 5), else the newest `asked` row
      (`../forge/records.md`) of that task in the card's project's `decided` document whose
      `at` is at or before the card's `since` (a person task with none
      takes the newest). The row's reach says why: "Reached you because
      CLAUSE, which CLASS." CLASS is "asks you unless your dial is
      hands-off" for `ask`, "asks you, whatever your dial" for `must_ask`,
      "always waits for you" for `wait`, and, where the reach says the
      dial moved it (`../../domain/forge/attention.md`, 6, `Reach::moved`),
      "agents decide, but asks you because your dial is hands-on" for
      `decide`. CLAUSE names the reason's subject: for a reason
      `kind`, "it is a wording choice", "it retries or splits a failing
      task", "it is an implementation choice", "it changes only tests", "it
      adds a dependency", "it departs from a landed design", "it spends
      money past a budget", "it can’t be undone", "it changes what reaches
      you" (`rules`), "no kind of decision names it" (`other`), "it starts
      work on findings" (`findings`, `../../draft/home-for-a-person.md`,
      5); for a reason
      `set`, "it changes NAME", NAME the set's name the reach carries
      (`../../domain/forge/attention.md`, 6), or "one of PROJECT’s path
      sets" where it carries none. Where the reach carries an item's
      words (`../../domain/forge/attention.md`, 6), " under “WORDS”"
      follows the subject; no table is read for them. A
      reason `always` reads "Reached you because its goal always asks you."
      So: "Reached you because it changes budgets, which asks
      you, whatever your dial.", and a triager's group's: "Reached you
      because it starts work on findings, which asks you unless your dial
      is hands-off."
    - *A question with no row,* its project's document delivered and not
      `cut`: "Reached you because it was asked of you directly.": no call
      judged it, so it came by its route (kind 6,
      `../../protocol/configuration/settings-kinds.md`, 1) or without the tool. With no
      row and the document cut, refused, ended or not yet delivered, no
      line. A row whose reach says decided, which an option past the call's
      leaves, reads as none.
    - *A proposal,* "Reached you because a proposal always waits for whoever
      may accept it."; *stuck,* "It can't go on until you decide.";
      *funds,* "Reached you because money past
      a budget always waits for you." An approval, whose rule its context
      names, and a person task not in words, the person's own work, have
      no line.
    - *A finding the person holds* (1, *A finding that is the person's*;
      `../../draft/home-for-a-person.md`, 3), by *Tell temper*'s rule
      (*Where it goes*) read for the finding: with an area, "Reached you as
      AREA’s owner."; else, where the project's settings name a triager
      that stands and *Goes to* would name it "you" (the party `me`
      names), "Reached you as PROJECT’s triager: findings that no area
      owns come to you."; else "Reached you as PROJECT’s owner: findings
      that no area owns come to you." PROJECT is the project's name as
      `me` names it. Until the project's `findings` document is read, no
      line. It is drawn in the finding's detail facts, and on Home's card (`home.md`, 1,
      **Findings, drawn**, *A finding's own card*).
    - *A finding raised to the project's owners*
      (`../../domain/finding-holdings.md`, 8): a task's finding whose row's
      delivery is `held` and `raised` (`../forge/records.md`, 7), on the
      card of a party holding role 0, read before the person's own
      reasons: "Reached you because task T, which holds it, hasn’t heard
      it in six hours: it was offered and never taken." where its state
      is `delivered`, "…: it couldn’t be handed to it." where `blocked`.
      It leaves with the raise.
    - *A finding's acceptance asked*
      (`../../domain/finding-proofs.md`, 9): a finding whose row's `ask`
      names the party, or names the owners or is raised, for a party
      holding role 0: "Reached you because its fix landed in #M and only
      a person can say whether it fixes it.", M the claim's pull request;
      raised, "Reached you because party P hasn’t answered in six hours."
      The card's question is `Does #M fix finding P/N: TITLE?`, with
      **Accept** and **Reject**, a reject taking a reason, sent as
      `AnswerFinding` with the claim's number it showed. It leaves when
      the ask does. `Holds` gains `Accept { raised: bool }`, and the
      plural says "These reached you because their fixes landed and only
      a person can say whether they fix them." and "…because the persons
      asked haven’t answered in six hours."
    - *The domain's reason,* `pages::needs::Why`, gains `Finding {
      project: u32, holds: needs::Holds }`, `Holds` one of `Area { name:
      Box<[u8]> }`, `Triager`, `Owner` and `Raised { task: u64, blocked:
      bool }`, and is compared whole
      (`PartialEq`), Home on All projects reading two cards' reasons as
      the same where their `Why`s are equal (`home-across-projects.md`, 1,
      *Needs you*). A finding's is
      `pages::findings::why(root: &dyn Root, need: findings::Need<'_>) ->
      Option<needs::Why>`, which gives any other card's by
      `pages::needs::why`.
    - *In the plural,* the line Home on All projects says once for several cards
      (`home-across-projects.md`, 1, *Needs you*): "These reached you" for "Reached you",
      and its clause said of them: "it is a wording choice", "they are
      wording choices"; "it retries or splits a failing task", "they retry
      or split failing tasks"; "it is an implementation choice", "they are
      implementation choices"; "it changes only tests", "they change only
      tests"; "it adds a dependency", "they add dependencies"; "it departs
      from a landed design", "they depart from a landed design"; "it spends
      money past a budget", "they spend money past a budget"; "it can’t be
      undone", "they can’t be undone"; "it changes what reaches you",
      "they change what reaches you"; "no kind of decision names it", "no
      kind of decision names them"; "it starts work on findings", "they
      start work on findings"; "it changes NAME", "they change NAME";
      " under “WORDS”" and CLASS as they are. Then "These reached you
      because their goals always ask you.", "These reached you because
      they were asked of you directly.", "These reached you because
      proposals always wait for whoever may accept them.", "They can't go
      on until you decide.",
      "These reached you because money past a budget always waits for
      you.", and a finding's "These reached you as AREA’s owner.", "These
      reached you as PROJECT’s triager: findings that no area owns come to
      you." and "These reached you as PROJECT’s owner: findings that no
      area owns come to you.", and a raised one's "These reached you
      because task T, which holds them, hasn’t heard them in six hours:
      they were offered and never taken." and "…: they couldn’t be handed
      to it." One function of the view's shared words,
      beside the singular's (`temper_client_view::shared::why`), gives
      either form.
    - *Its card waits:* a card of a question, on this page and on Home,
      draws once its project's `decided` document is delivered or its watch
      refused or ended, as the column waits for the inbox, so that a line
      never moves the choices under a finger.
  - *No Stop asking:* the line offers no act. What reaches a person
    changes only by a change to `.temper/`, reviewed as code
    (`../../domain/forge/attention.md`, 6); Stop asking and Keep asking,
    which wrote kind 8, are gone (`../../draft/autonomy-dial.md`, 6).
  - *A subject's object,* its plural, which Decided for you and How work
    runs name (`home-decisions.md`, 1; `settings-workflow.md`, 1):
    "wording choices", "retries and splits", "implementation choices",
    "test-only changes", "new dependencies", "departures from a landed
    design", "starting work on findings", "changes to NAME", with the
    words the reach carries after it as in CLAUSE.
  - *Its path* (`../../draft/autonomy-dial.md`, 5.2 and 6): a question
    card whose need part holds a path (`../forge/parts.md`, 3, `NeedPart`)
    has a Through fact on the need's page only when the chat did not
    judge it. A chat's card's page links the question it asks about,
    its asker's, read only. The path line remains on Home's cards, in `temper-path`,
    from one domain function every shell calls (`pages::needs::path`),
    its words the view's shared ones, so that the TUI's walk says it too.
    Its nodes in order, joined by " → ": `build`, `repair` and
    `resolution` as those words; `change N`, `goal N`, `milestone N` and
    `task N`, N the node's task; the chat `your chat N`. Then ": " and
    the chat's judgement: for a chat's card, "asks you (SUBJECT)" from
    the card's reach; otherwise, where the project's `decided` document holds
    the chat's asked row whose `answered` names the path's node before
    the chat and the card's question (the card's task is the chat,
    `../forge/parts.md`, 3, *`path`*), "asks you (SUBJECT)", SUBJECT the reach's kind as
    `.temper/` names it, its set's name, "a path set" where it carries
    none, or "always" for `always`; with no such row and the
    document delivered and not cut, "didn't judge it"; otherwise nothing
    after the nodes. So: "build → change 811 → your chat 805: asks you
    (dependency)": the chat's pick is the card's recommended choice, so
    no "suggests" follows (`../../draft/answered-where-asked.md`, 7). The arrows say that each node
    below the chat passed the question up; why a node asked is the why
    line's. The card waits as it waits for its why line.

### 1.5 Only you

- **Only you** (`../../draft/what-reaches-you.md`, section 8;
  `../../draft/surfaces.md`, section 4; the whole story's `needs.html`): what
  only the person can do and no choice answers, listed apart on *Needs
  you*: a sign-in of their own that is signed out, or a login their account
  reads as expiring. Work goes on around it: the runs that need the account
  wait for it (`accounts-words.md`, 1, *A run's wait*), and nothing else does.
  - *Its read,* `pages::only_you`, one domain function every shell may
    call, from the `accounts` document every page holds (jig's
    `client/domain/contract/documents.md`, 1, and `jig/docs/design/client/domain/contract/watches.md`, 1.1), read and never kept. An item
    is the deciding source, the first supplied, of an account the person
    holds (`AccountHolder::Party`, the party `me` names), but the
    playground provider's (`../forge/family.md`, 7), as the rail's mark reads it (`../view-navigation.md`, 1), whose
    kind is a sign-in or a program's login, and which is signed out
    (`SignInAgain`) or reads `expiring`, signed out where both hold: the
    source whose state holds the account's work (`accounts-words.md`, 1, *The composer's
    line*). Items keep the document's order of accounts. A key, a source
    needing no credential and the deployment's accounts make none. With no
    document delivered there are none; a document `cut` gives the items it
    holds, its head counting them "N+".
  - *It shows* once the inbox has answered and an item is read (`home.md`, 1, *A page's
    parts*), on the unfiltered and a filtered page alike, since an account
    is no project's. It joins neither the cards' count, Needs you's head,
    the rail's count, Home's needs sentence nor Done's rule: Done holds with
    no card open, and Only you follows its "Home".
  - *The region,* named by its heading, after the cards' *Answered*, or
    Done's "Home", and before *Decided for you*, wherever the page draws
    that, on a phone too: a `section-head`, the level-2 heading "Only you ·
    1", at its right "work goes on around it", muted. Then
    `temper-only-item` an item, the mock's `.card`, gap 10, as `needs.html`
    draws it (`../../draft/surfaces.md`, 13):
    - its from line, the mock's `.from`, in the sans, 13 px and muted,
      where a need card's is in the mono: the chip `temper-chip`
      "Deployment", where Accounts is (`settings.md`, 1), then "an LLM
      account";
    - its question line, `.q`, 16.5 px, by its source as Accounts words it
      (`accounts-words.md`, 1, *An account*: "ChatGPT sign-in", "Claude Code login NAME"):
      signed out, "Your ChatGPT sign-in is signed out. Sign in again?";
      expiring, "Your Claude Code login claude-alice is expiring. Sign in
      again?";
    - its act alone, "Sign in again", a link in the look of the
      recommended `.choice`, primary, with no "recommended": to `Accounts`,
      whose row holds the sign-in (`accounts-words.md`, 1, *Each state*). On a phone it is full
      width and at least 44 px tall.
  - *Its acts' end:* signing in again renews the account of the same
    subject (jig's `domain/accounts.md`, 3.3), and the item goes once the
    document says so. Nothing else is sent from it.

## 2. Open questions

- **The approval flow after landing** (`README.md`, `../forge/records.md`, `settings.md`, 2): check the card's
  rendered look, the owned-Forgejo review link's sign-in, and a real human
  review on each forge. The joint-world Forgejo story holds the card and
  its files-page link in place of a browser step (`../../testing/checks.md`,
  3); GitHub's composed box story and live proof are separate
  (`../../testing/README.md`, section 7). Default: client and view tables,
  with no approval added to the terminal inbox in this round.
- **A message question read whole** (1, *Whole*, *Cut*): a message has
  no `TaskText` read for its words. Default: the document's bounded words,
  an explicit cut notice and a link to its task's conversation. Reading
  that question whole needs a read of its own or carrying its whole words.

- **The asker's lineage on a question's card** (`mockups/world-solo.js`):
  it needs the asker's documents on the inbox page. Default: the asked
  task's link (`README.md`). A question's choices are its words' (`../../domain/agent/agents.md`,
  2), and a retraction of a sent answer is jig's, which has none: the
  client holds an answer before it goes (`README.md`).
- **The browser's updates** (1; that request): they leave the
  browser's page and no page replaces them, `Seen` marking staying as it is.
  Default: the terminal's list alone draws them.
- **"Add $10" on a funds card** (the greenfield mock's `needs.html`; that
  request puts budgets last): an act that widens the budget in place. Default:
  Release and Leave it, the hold's own acts.
- **A chat's own question, as a card** (the mock's `n-license`; that request):
  a chat's question in its words stays in its conversation, with no inbox
  entry. Default: as it is.
- **Across projects, in one project** (1, *Its intro* and an item's
  "PROJECT ›"; the look request `one-project`, which settles the switcher
  alone, `../view-navigation.md`, 1, *All projects*): on `/needs` with one project, the
  kicker reads "All projects · Needs you" and each item "PROJECT ›",
  though the switcher names the project. A look question for the user.
  Default: as they are.
- **A maker's own pending proposals, listed** (1, *By its kind*; the
  draft `../../draft/proposal-reach.md`, 2): a party's proposal waits in
  the inbox of those who may decide it, so a maker who decides none of
  its own finds no card for it, and its Withdraw is reached from ctl's
  `proposal withdraw` alone. Default: no listing of a party's own
  proposals; the card's Withdraw is where the card is drawn.

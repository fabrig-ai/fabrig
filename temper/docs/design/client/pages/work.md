# Work and Goals

## 1. Work on Home and the Work and Goals pages

- **Work on Home** (`home.md`, 1.1, *Work sections*) shows In flight and
  recent landings below Dashboard's tiles. The project's **Work page**
  (below) uses the same In flight section, followed by its ended work.
  Goals, Changes and Waits keep their own pages and addresses.
  - **Its reads:** the project's live work roots, a task query with
    `work_roots` on and no label, requester, tracking or executor key
    (jig's `client/domain/contract/reads.md`, 1.1); the project's `ways`
    in offer order, its needs, `changes` for the landing and queue facts
    (`../forge/records.md`, 9). Folded progress and attention are facts on
    the roots' rows and parts (`../forge/parts.md`, 3); no read is made for
    a folded row. Goals and Changes keep the goal, gathering, change and
    chat lists their own views and filters read.
  - **Complete live lists.** The root watch and the lists of live goals,
    milestones and chats use the complete live task reader (`tasks.md`,
    1.1). Placement and counts use complete live rows, not watch windows.
    On refresh the last complete rows stand until replaced; a failed
    traversal isn't a replacement. Ended marks alone don't traverse a
    live list. Where a live and ended copy coexist, the live one wins.
  - **Its budget** (`../../draft/archive/page-round-trips.md`, section 2): a cold
    open or reload of Home's Dashboard, Work, Goals under each of its
    four filters, or Changes is drawn whole in two waves and two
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
      goals", opening a piece, choosing a filter); values the stream brings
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
      from most of them, and closing the others only to open them again on the next page would
      cost requests that keeping them doesn't.
    - *The page's members in the batch* are its reads above, with the
      frame's and the session's. Work opens its first ended page there
      too. On Goals, the lists the filters use also open in the batch,
      with their ended reads. Changes opens none of them: its reads are
      the changes document, the live work's roots and the ways
      (`../forge/pages.md`, *Changes*), and on entering it the goals,
      milestones and chats lists and the project's needs close, to open
      again on Home or Goals.
    - *Its test,* focused, in `temper-client-view`'s suite: the linked
      client root (`temper_client_domain::Domain::new`) and the view, with
      an engine double that answers every exchange of a wave at once and
      sends each opened watch's first value over the stream, counts a cold
      open's waves and requests until it is drawn whole and sends nothing
      more: on a small project and on one at the client's bounds (32
      goals live and ended, 16 chats, 16 milestones with their goals, 64
      changes queued and landed, or each list's bound
      where the client's limits give another), both within `BUDGET` and
      equal; Work's window includes ended pieces; under each filter,
      Goals' Needs among them; read by the
      deployment's owner with a playground running, the frame's most; and
      a reload with kept keyed requests, the page within `BUDGET` and the
      kept requests on their own routes beside it.
    - *While open* (`../../draft/steady-pages.md`, sections 4 and 7): a
      delivery starts no read but what its own document asks, a cut live
      list's window moving (*Complete live lists*), an ended group's mark
      moving (`../forge/parts.md`, 6), a card left off
      (`needs-you-state.md`, 1, *The needs' rows*), or a row the person
      opens; and what one settling starts goes in one exchange
      (`../../draft/archive/page-round-trips.md`, section 3). Home
      (`home.md`, 1, *Its budget*) and the separate filter pages send no request
      across a run of deliveries that move neither what they draw nor a
      live tail, and at most one exchange for a change in a whole list or
      a new need. Cursor reads use the cut live list's own pace. Its tests
      are focused, beside the budget's, on a small project and one at the
      client's bounds, on Home, Goals and Changes, each opened whole
      and then delivered to: equal values of every watch it holds, the
      rail's `inbox` among them, with no request; a list's row changed and
      a need added, each drawn after at most one exchange; and a need
      replaced past the rail's window, drawn from the project's needs
      watch with none. On Changes, which holds no project needs, a
      changed rail `inbox` sends nothing and moves nothing the page
      draws, and an equal `me` reads the rail's people again only when
      its `members` mark moves.
    - *Beyond the window:* in a focused joined client and engine world,
      start nine equal-priority live goals in a project with an eight-row
      window, open Home's Dashboard, then start a tenth goal on its own.
      The watch's head stays put. Home's Work tile goes from nine to ten;
      Dashboard's In flight gives the new piece its own row and Goals' Under
      way lists it.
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
      beside *While open*'s, on Home, on a small project and one
      at the client's bounds: let go and shown with nothing changed, the
      two requests and every opening naming its digest, the page's text
      as before and the rail's word "Live" at every turn; let go with a
      list's row changed and a need added meanwhile, both drawn from that
      batch's deliveries; and the shell's, kept and hidden, no drawing
      across a run of deliveries, then one at shown
      (`../web/shell.md`, 1).
  - **Its head:** Goals keeps the shared kicker, count heading, landing
    line (`../forge/pages.md`, *The landing's line*) and filters;
    Changes no longer does, its head being Work's with Goals and Waits
    as quiet links (`../forge/pages.md`, *Changes*), and Dashboard does
    not draw that head. While its counts are pending the browser holds
    the heading line unnamed and the terminal prints no line. The counts
    use words to nine, then digits. Its filters keep their counts; “All”
    opens Home on Dashboard. Waits keeps its own filters and reads.
  - **All** is Dashboard's two sections in order, In flight and Landed, each drawn
    only while it has rows. Each draws as soon as its lists and those of
    the sections above it have answered. In flight needs the complete
    root list and the ways, needs and changes watches; Landed needs the
    changes watch. Refused, ended or
    failed lists count as answered with none; the frame does not hold a
    section. No folded row waits on a read of its own.
    - **In flight · N,** with "what needs attention first, then newest
      started" at the right. **One stable list:** one row per live piece.
      A part not made keeps its last decoded facts (`../forge/parts.md`,
      5), so deliveries do not fold open lines or displace rows whose facts
      haven't changed.
    - **Landed, last 24 h · M,** with "Changes" at the right, a link to
      `Changes { project }`. M is the number of pieces in the shared
      Home landing window, not of changes into goal branches (*The
      landing window*, below). With none, do not draw the section.
  - **What goes where:** a piece is a task that names its way in `recipes`
    and identifies itself as `work`, not necessarily a requester-tree
    root. A conversation isn't a piece: its own recipe set organizes the
    chat, not a way's start. An accepted offer shows as the piece it
    starts, not on a chat row. The same test applies to every start,
    whatever its recipe or starter. A way no longer offered still names
    the work it started. Members of a piece appear under its opened row,
    not as pieces of their own.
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
    with temper's widest state in the 1366 × 745 cut, and for about 57
    beside a way's word as wide as "implementing", the state column
    taking its widest word (*A way's word*; chosen 2026-12-12). In
    column order:
    - **Tag:** the root's `recipes.name`, not a template's word. Use the
      way's current place in `offer`, with one palette shared by all
      ways. Each place has its own style, as do the fallback way tag
      and a direct task's recipe tag. The colours are ground then words:

      | Place | Day | Night |
      |---|---|---|
      | 1 | `#e3e9f3`, `#2c4a86` | `rgba(120, 150, 220, .2)`, `#bccbec` |
      | 2 | `#e9e4f3`, `#583d96` | `rgba(160, 135, 230, .2)`, `#d1c4f2` |
      | 3 | `#dbebf3`, `#125d7c` | `rgba(83, 176, 222, .18)`, `#aad9f2` |
      | 4 | `#ddece8`, `#1e665c` | `rgba(80, 190, 170, .17)`, `#a9e0d6` |
      | 5 | `#f1e7d3`, `#83560f` | `rgba(220, 170, 80, .18)`, `#eed3a0` |
      | 6 | `#f1e2e8`, `#8a3456` | `rgba(220, 120, 160, .17)`, `#efbad0` |

      Past six or no longer offered, a 1 px inset `--gf-line-2` and
      `--gf-ink-2` words. The tag is a button when there are direct tasks.
    - **Name:** the root task's own title (jig's one title, a renamed
      chat's name), not a pull request's. One link to its Work in the browser (`piece.md`,
      1), ellipsized on overflow, with the whole title on hover. The
      terminal keeps its Task link. Only for the party who accepted the
      chat's offer that started the piece, add ` · from your chat “NAME”`
      to the hover, NAME the chat's title as jig gives it, its saved
      opening title where jig no longer holds the chat (`../forge/parts.md`, 3, *WorkPart*).
      After the name, 8 px apart, the owed mark where
      positive: "1 red", "2 reds", 12 px mono in `--gf-signal`; cut the
      name first, never the mark. Its title is Home's reds line's title
      (`home.md`, 1, *Work*). Owed reds still rank in attention, never
      replace the state.
    - **Bar:** 100 px × 5 px; one segment per part, 3 px gaps, up
      to and including eight. Done in `--gf-ink`, live in `--gf-goal-running`,
      waiting segments outlined in `--gf-line-2`, and the rest `--gf-line`.
      Past eight, one continuous proportional bar with the same categories.
      Its figures are the root line's ordinary tally (jig's
      `domain/tasks/lifecycle-endings.md`, 3), counted as *How a bar
      counts* (below) says: whole, never the opened rows or a subtree
      census, and no read of its own.
      - *No parts yet:* a root with no part that is no change draws the
        bar as an empty track, `temper-flight-empty`: the bar's own size
        and place, its ground `--gf-line`, named "no parts yet", and no
        count. While its state is moving, a soft light crosses it,
        `temper-flight-sweep`: a band 40% of the track's width, a
        gradient from transparent to `--gf-goal-running` and back, from
        left to right in the first 60% of every 3.2 s, then still,
        clipped by the track; under reduced motion, the track alone.
        Nothing else on the line moves. Waiting, paused or needing you,
        it is the track alone.
      - *A change* has no bar and no count (*A change's step*, below).
    - **Count:** done and total, "10 / 16", muted 12 px mono, right in
      52 px. None on the empty track or for a change.
    - **State:** the domain's same state as Home's Work tile (`home.md`,
      1, *Work*), its title on hover. At 13 px: needs you, stuck and
      failed `--gf-signal`; landing `--gf-good`; waiting and paused
      `--gf-muted`; moving and repairing `--gf-ink-2`. A change whose
      state would be moving says its step instead (*A change's step*),
      and a piece that is no change says its way's word where its part
      sends one (*A way's word*), each in moving's colour.
  - **How a bar counts** (the look request `work-states`, 4): every bar
    of a piece counts its parts, its ordinary direct delegates, alike:
    In flight's line, a piece's own bar and a part's row on its page
    (`piece.md`, 2). A part is:
    - *done,* ended done, landed among them;
    - *waiting,* live with nothing running for it: held, paused among
      them; waiting on a party's answer, a need in its live subtree
      (jig's *a party*, `jig/docs/design/domain/engine/views.md`, 3);
      kept by its own question to its requester; kept by its
      dependencies with no live delegate; or not yet started, waiting
      for room;
    - *live,* any other live part: at work, or with work under it,
      whatever it waits on itself. A change whose implementer runs is
      live, though the change waits for it, and so is a kept change
      building from its checked dependencies;
    - *the rest,* ended otherwise: failed, closed or set aside.

    jig's ordinary tally splits a line's live delegates by this rule, so
    In flight's line and a part's row take their figures from it. A
    piece's own page counts its rows instead, each by the state its row
    says from the same facts, so that its bar and its rows never
    disagree. The rule's why: a part's own phase alone counted a change
    waiting on its own implementer as waiting, and a goal's bar said six
    of ten waiting while two of its rows said running.
  - **A change's step:** a change, the task the forge's change procedure
    runs (its chip's executor), is how its tasks, a build, repairs,
    resolutions, merges and reviews, get done, and their number grows
    with trouble, so it is never counted as parts. Wherever a change is
    a row, a part's on its piece's page or a piece of its own on In
    flight, it has no bar and no count, and where its state would be
    moving or running it says what it is doing: "building" while its
    producer writes it, "repairing" while a repair after a red check or
    a rejected review runs, "resolving" while a merge conflict is
    resolved, "in review" while a review runs, and "running" where its
    facts don't tell these apart. Its other states, waiting, paused,
    needing you, stuck, landing, and its ending are said as for any
    row. The step is the change's own fact, `ChangePart`'s `step`
    (`../forge/parts.md`, 3), so Home's work-roots query names
    `CHANGE_PART` beside `WORK_PART`, in the same batch, and a change
    of an engine that sends no step says "repairing" where its
    attention is repairing and "running" otherwise. A step words only
    a live row: a change that waits says "waiting" whatever its step
    (*How a bar counts*). Sending the step was the user's to decide,
    as a change of the client wire's layout (`../web/look-requests.md`,
    6), and they chose it on 2026-12-06. Where the part sends a word
    (*A way's word*), the change says it in place of "building" or "in
    review", so a stock change says "implementing" while its implementer
    writes it; "repairing" and "resolving" stay temper's.
  - **A way's word** (`../../domain/ways/doing.md`, 3): a row's
    `ChangePart` may send `doing`, the word its way's recipe gives what
    its task does, resolved by the engine (`../forge/parts.md`, 3). A
    live row says it, in moving's colour, where it would say the generic
    running word: "moving" on In flight's line of a piece that is no
    change, "running" on an opened line's task or a piece's part
    (`piece.md`, 2), and a change's "building" or "in review" (*A
    change's step*). Waiting, paused, needing you, stuck, failed,
    repairing, resolving, landing and the endings stay temper's, whatever
    is sent: they are temper's landing machinery, the same in every way.
    With no word, or from an engine that sends none, the row says what
    it said before. The word is the way's text, drawn as sent and cut by
    the state's cell as any state is; it changes no bar, no count and no
    order (*How a bar counts*), and Home's Work tile still counts the
    piece as moving.
  - **Opening a line:** its tag button has `aria-expanded` false while
    folded, true while open; a second act folds it. Open, a 1 px inset
    outline in the tag's foreground. Multiple may be open, each by its
    own task. A delivery does not fold them; leaving the list (including
    switching to Brief), changing project or changing credential drops them.
    Direct tasks in task order sit below the name, no cancelled ones.
    Give the mark (✓ in `--gf-good` for landed or done, ▸ live,
    · waiting, – closed, as *How a bar counts* counts the task), then
    the recipe's name, muted 12 px mono in a
    58 px column, then the linked task title at 13.5 px on 22 px. Use
    the retained recipe name, including a change procedure's named
    writer and review recipes; leave the column blank for an unnamed
    child. The count column gives the recorded clock where the task
    landed. The muted state is "landed", "done" or "closed" once it
    ended, and while live the word its row says on its piece's page
    (`piece.md`, 2, *Parts · N*): a change's step, its way's word,
    "running", "waiting", "paused" or "waiting on you". The direct delegates' live watch and ended read start
    only on opening; release them on folding, departure or removal.
  - **The landing window:** `landed_default` (`../forge/records.md`, 9)
    in the person's current clock hour and the 23 before it, including
    the first hour's boundary and excluding future walls. Select a
    piece at its newest such landing, by the work root of the landed
    task. Keep a landing with no piece under its own change task. Sort
    newest first, then lower change task; keep the chosen row's commit,
    names and wall together. Home's Landed tile, its Work sections and
    Changes' Landed, last 24 h (`../forge/pages.md`, *Changes*) use the
    same selection; redraw at the next local hour even without news.
    `ChangesLanded` appends `work: option WorkLanding = none`, with
    `WorkLanding { piece: ChangeFrom, inside: option ChangeFrom }`, the
    log's provenance (`../../domain/after-landing-storage.md`, 1).
    Older rows can use the existing bounded lineage lookups when these
    establish actual way-root facts; `goal`, `chat` and `milestone` remain
    separate facts for other views. This does not move the wire version.
    - The hour chart is in Home's Landed tile (`home.md`, 1.1,
      *Its tiles*), not below the section head.
    - A row 14 px on 20 px, 8 px padding above and below and a rule.
      Time and a `--gf-good` check in a 96 px mono 12 px column, by
      `../view.md`, 6's clock; the linked piece's own title, or the change's
      title for a landing with no piece. In the browser the row opens the
      named task's Work (`piece.md`, 1); the terminal's destination stays
      unchanged. For a piece inside another piece,
      " in TITLE" in muted 13 px, using the nearest other piece on the
      requester's chain. The short commit is at right in faint 12 px
      mono (`../web/public.md`, 3). Show the newest eight, then a
      folded "N more in the last 24 hours" at 13 px with the rest
      underneath. No note counting goal-branch changes.
  - **On a phone** under 760 px, In flight has a tag, a name with its
    mark, a 44 px bar and the state, no count, and 11 px padding above
    and below. An opened line's rows start at the tag's edge. Landed
    retains the times and titles; no containing piece or commit.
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
    lists have answered (`README.md`'s intro; *All*, above). A section
    with no rows is left out.
  - **In the terminal** the section headings are lines; an
    In flight line reads tag, linked name, reds, count, state as above,
    without a bar or opening. Landed has no chart; its rows are links.
- **The Work page**, `Work { project }` at `/<project>/work`, opens from
  Home's Work tile or the open project's Work rail entry (`../view-navigation.md`, 1). It uses Tasks' `temper-work-page` frame and 760 px
  column: a kicker "PROJECT · Work" and the Tasks-style headline
  "N in flight." in digits, from the complete In flight list. Hold the
  heading's space without a count until the list answers.
  - **In flight** is Home's Dashboard section, including attention order,
    folded facts and opening a line. No recent landing section here.
  - **Ended**, with "newest first" at the right, follows In flight. One
    line per ended work root, whatever started it; newest end first,
    ties by ascending task number. It uses the In flight row grid:
    the way's recorded tag in the current offer colour (no tag where
    unnamed), the root's linked title, an empty bar column, the age
    in the count's right-aligned muted mono, and the outcome at the
    state's left edge. Age uses the short span from `ended_at`
    (`../view.md`, 6): "26 min", "3 h", "1 d". A summary-only line keeps
    those facts but its title is plain text; the task page is gone
    (jig's `protocol/store/retention.md`, 7).
  - **Outcomes:** "✓ landed" for done with the typed landing result
    (`goal.md`, 2), "✓ done" for other done results, "✕ failed" for failed,
    and "– closed" for cancelled. The words are muted, the checks good,
    the cross error coloured, and the dash muted. A push or a report is
    not evidence of landing.
  - **One alignment:** only on this page, both lists have a 76 px tag
    column (long names ellipsize) and the same outcome/state column,
    at least 64 px. Desktop retains In flight's bar and count widths.
    At 760 px and under both lists use tag, title, 44 px, state: the
    44 px holds In flight's bar or Ended's age. There is no Work phone tab.
  - **Reads:** In flight opens the same root watch with its parts, ways,
    project needs and changes as on Dashboard. Ended adds one task
    query in the opening batch, `project` and `work_roots` with phase
    Ended, no other filter or row part. The ended-work index supplies
    the order and cursor (jig's `client/domain/contract/reads.md`, 1.1).
    It also supplies the ending, way and summary-only fact: no per-row
    read. Leave out conversations and let the complete live list win
    over any ended copy. Do not lose that copy from the held ended page;
    it may be shown once the live row goes.
  - **Moving and paging:** use the project work-roots watch's ended mark
    to refresh from page one (`../forge/parts.md`, 6). Keep the last
    good list until the replacement answers; a new first page replaces
    the whole loaded prefix. Do not append a continuation made across a
    mark change; start from page one. The Goals-style "Show more" uses
    the ended cursor as long as it exists, even after an empty cut
    page. One page is outstanding at a time; a refused unknown
    continuation restarts at page one. Leaving the page or changing
    project or credentials releases its reads and opened lines.
- **Goals** (the greenfield mock's `goals.html`), at `/projects/<project>/goals`,
  in the project's frame, keeps the shared head and filters, "Goals"
  current. Under them are the project's goals, the filter in its address:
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
    "Under way" running, paused, waits and waits for room, "Ended"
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
  | running | any other live | "running" |
  | landed | ended, done | "landed " and its end in the clock form (`../view.md`, 6) |
  | closed | ended, cancelled | "closed" |
  | failed | ended, failed | "failed" |

  No state says "planning" (the look request `work-states`, 1): a goal
  under way with no parts yet says "running", as any goal under way
  does, until ways declare phases of their own. Its headline below, and
  a goal page's planning words and dots (`goal.md`, 2), still say what
  its agent does, not its state, and stay.

  A row's **headline** is its report's. With no report: "Planning from the
  draft." running with no delegates; "N of M tasks done." running or paused, N and M in
  number words to nine, digits after, its first word capitalised, "Five
  of six tasks done.", "Five of 12 tasks done.", "None of six tasks
  done." for none (`../../draft/home-for-a-person.md`, 3), N its direct
  delegates ended done, whatever they did, since `TaskLine` counts no landings
  (`../README.md`, section 5); "Landed." landed;
  "Closed by you." closed; "Failed." failed; a goal that needs the person
  takes running's words, "Planning from the draft." with no delegates. A goal that waits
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

# A chat in its own copy

The terminal's chat in its own copy of the repository
(`../../../draft/one-door.md`, 3.1, 3.2 and 4; the engine's
`../../../domain/copies/README.md`), the first of the terminal's steps
(`../../../draft/one-door.execution.md`, C5), from the user's own design
of 2026-12-01: the launchpad's box starts one, its first line says what
it is and how it ends, its standing offers stand under the box as a
question's choices do, Enter accepts one, and a close moves its work to
its person; from the user's design of 2026-12-05, the pane beside its
conversation holds the copy's changes (10). It is drawn as a chat is (`chat.md`), with what this
document adds; an Ask temper chat, a talk and a chat of the old kinds on
the record are drawn as before. The root's reads and acts below are the
browser's too, which draws a chat's offers its own way
(`../../pages/chat/README.md`, 1, *A chat in its own copy*), but for the
launchpad's `Act::StartCopyChat`. Every frame
below is illustrative: its words and look are refined on the recording
(`../../../draft/tui.md`, section 5).

## 1. Starting one

- **The launchpad's box** with a project: Enter on words that are no
  command starts a chat in its own copy of the root's project's
  repository: the root's `Act::StartCopyChat`, which sends the client
  wire's `StartChat { project, words, budget: as_allowed { cap: none },
  llm }`, family FORGE, keyed as every act of
  the root's is. The engine runs the project's `[chat]`, or the stock's
  (`../../../domain/copies/README.md`, 6; `../../../protocol/ways-toml.md`,
  1.1). `llm` is always the model, effort and account the launchpad's
  picker shows, with the speed where the person chose one: the person's
  choice there (`README.md`, 2, *Offered*: `/model`, `/effort` and
  `/speed` on the launchpad), else the chat template's default with its
  default account (`../../pages/chat/composer.md`, 1, *The default
  account*), so that the chat starts on what the launchpad showed, its
  account named (the user's request of 2026-12-06). With no model shown,
  `llm` is none and the engine takes the default
  (`../../../domain/copies/README.md`, 6). No budget is asked: the chat
  may spend what its person may (`../../../domain/copies/README.md`, 5).
- **Its answer:** `Started { task }` opens the chat, the root at its
  `Chat { task }`, followed as a chat started from the launchpad is, the
  box's words gone with the start. `WorkRefused { words }`, the engine's
  words, and `CoreRefused`, jig's words, leave the launchpad standing
  with the words kept in its box and the refusal under it, as a refused
  start is drawn today (`README.md`, 2, *`/ask`*); an answer lost is
  drawn as a lost start's.
- **Its placeholder:** "What do you want to do in PROJECT?  / for
  commands", PROJECT the root's project's name, then two spaces and the
  terminal's phrase (`README.md`, 1, *The box*). The box is named "New
  chat" there, its name the tree's and not laid.
- **`/new`** opens a blank New chat composer (`README.md`, 2,
  *Pressed*). Enter on a first message there takes the same copy start
  as the launchpad's box; entering the composer alone sends nothing.
- **With no project** the box takes commands alone, as before
  (`launchpad.md`, 7, *No project yet*).
- **The other starts:** `/ask` and `/ask WORDS` ask Ask temper; `/talk`
  talks with a role. `/draft` and `/goal` are gone
  (`../../../draft/ways-only.md`, 7; `design-session.md`, 1). `/change` goes: from Start, from `/`'s list and
  `/help`'s note, with its words and its place not yet started; typed,
  it is a name the TUI doesn't offer (`README.md`, 2, *Offered*).
- **Asked by the TUI alone:** only the TUI's host acts
  `Act::StartCopyChat`; the browser's Home keeps asking Ask temper, and its
  `NewChat` sends the same `StartChat` by its own `Act::StartChat`
  (`../../pages/chat/README.md`, 2).

## 2. Its reads in the root

- **Its copy:** the root's `Chat { task }` page watches its chat's copy,
  in the terminal and the browser alike, the
  client wire's `Watch::Copy(CopySubject { task })`, family FORGE, as
  `temper ctl task show --until offered` does. Its answer,
  `CopyAnswer`, is delivered again as the copy, its offers and its work
  move (`../../../domain/copies/following.md`, 7). `Chat::copy` reads
  it: unknown until the watch answers; none where the engine answers
  that the chat holds no copy; else the answer.
- **Read again** when the chat is opened, its page's watch new and
  holding nothing, and when its link is replaced, the watch opening
  again on the new stream naming what it holds (jig's
  `client/domain/client/watches.md`, 1 and 2): so an offer made while
  the chat wasn't shown, its person away or the machine asleep, stands
  under its box once the chat is. A page opened while its stream was
  already gone on the engine is no exception: its opening drops that
  stream, and opens again with the next (jig's
  `protocol/client/wire.md`, section 2), never leaving the chat with no
  copy.
- **A chat in a copy** is one whose watch answered a copy: everything
  below stands on such a chat alone, and while the watch is unknown the
  chat is drawn as before.
- **Its accepts:** the page keeps each accept it sent (5), the offer as
  it stood and its exit beside it, and its answer, for the page's life,
  in the order sent; nothing is stored (`Chat::accepts`).
- **Its changes,** in the terminal alone: the page reads its copy's
  base and turn spans as 10 says, and keeps the answer that stands for
  each, a `CopyChangesShown`, for the page's life
  (`Chat::copy_changes(since)`, none before one is taken), and each
  ended run's turn span answer by its attempt (10, *Each run's*).

## 3. Its first line

Illustrative, at 80 columns:

```
A chat with its own copy of cowsql, from main at 3f9c2a1. When it's ready: Land
· Hand it over · Start a milestone

❯ Retry a short io_uring write once
```

- **The conversation's first entry,** before the chat's request, once
  the watch has answered a copy: one paragraph, dim (`tui-hint`),
  wrapped at its room as skein wraps a paragraph (skein's
  `ui/screen.md`, 5.1), with no mark.
- **What it is:** "A chat with its own copy of NAME, from BRANCH at
  BASE.": NAME the project's home repository's name, as the root reads
  it (`home::repository`, `Repository::In`'s `name`), else the project's
  name; BRANCH that repository's landing branch, as the root's forge rows
  hold it (the forge row's `repositories`, `Adoption.landing`); BASE the
  copy's base, `CopyAnswer.base`, its first seven hex digits. Where no
  row names the branch, as on a playground, " from BRANCH" is left out:
  "A chat with its own copy of hello, at 3f9c2a1."
- **How it ends:** where the copy has exits, a space, "When it's ready:
  " and each exit's headline (`CopyAnswer.exits[].headline`) in their
  order, which is `offer`'s (`../../../domain/copies/README.md`, 6),
  joined by " · ". With none, the first sentence alone. This is how a
  person learns the project's exits: no command lists them
  (`../../../draft/one-door.md`, 4.4).

## 4. Its offers

Illustrative, at 100 columns:

```
❯
────────────────────────────────────────────────────────────────────────────────────────────────────
An offer · Enter accepts it
❯ 1. Land · Retry a short io_uring write once                                    opens its change
     Land this? It lands after CI, once up to date.
  2. Tell it something else
```

- **Which:** every standing offer of the copy, the landing exit's
  `CopyAnswer.offer` and the others' `CopyAnswer.offers`
  (`../../../domain/copies/offers.md`, 2), newest first: the greatest
  number first. They are the latest answer's, the copy read again as
  the chat opens and as its link is replaced (2): an offer made while
  the chat wasn't shown is drawn as one made while it was.
- **Where:** an options menu in the region `tui-list` under the box, as
  the chat's question's is (`chat.md`, 2), while the box is empty, no
  other list stands and the person hasn't set it aside (7). The chat's
  question, or its card (8), comes first: while its list stands, the
  offers' doesn't.
- **Its head** (`tui-list-head`): "An offer · Enter accepts it" while
  one stands; with more, their count, a word up to ten as the
  launchpad's headline counts (`number_word`), else figures, then
  " offers · Enter accepts the one picked": "Two offers · Enter accepts
  the one picked".
- **An offer, one choice,** numbered "1. ", "2. ", the newest active:
  its exit's headline, " · " and the offer's title
  (`StandingOffer.title`).
  - *Its exit* is the one of `CopyAnswer.exits` whose `name` is the
    offer's `way`; an offer with no way is the landing exit's, the first
    exit whose `kind` is landing, as the engine reads it
    (`../../../domain/copies/offers.md`, 3.1). An offer whose way names
    no exit now has the way's name in the headline's place.
  - *Its side,* dim, at the row's end: "opens its change" for a landing
    exit, "starts it as this chat's work" for any other, by the exit's
    `kind` (an offer whose exit is not found: landing with no way, else
    delegate). It is left out where the row can't hold the choice's words
    and it with two columns between.
  - *Its prompt,* the engine's `prompt` as it comes, under the choice,
    five columns in, where the choice's words start after "❯ 1. ", wrapped
    within that margin, dim. With no prompt, no line. The engine words
    it (`../../../domain/copies/offers.md`, 2); the TUI adds nothing.
- **Last,** "Tell it something else", numbered after them.
- **The same code for every way:** nothing is chosen or worded by a
  way's name, a stock way's included; the words are the exits' and the
  offers' own.
- **Moving:** Up and Down move the active choice and Enter takes it, the
  box keeping the focus, as the question's list (`chat.md`, 2).

## 5. Accepting

- **Enter on an offer** acts the root's `Act::AcceptOffer { offer }`,
  which sends the client wire's `AcceptOffer { project, task, offer,
  budget: as_allowed }`, family FORGE, keyed as every act of the root's
  is, so that the client's resend after a lost link returns the engine's
  first answer (`../../../domain/copies/offers.md`, 3.1). No budget is
  asked: the prompt says what the work may spend. While an accept is
  asked, Enter on the list sends nothing more, and says so (*While it is
  asked*); an Enter after its answer is another accept, with a key of
  its own.
- **While it is asked,** a line says so at once, until the accept's
  answer takes its place (the user's report of 2026-12-12: three Enters
  over 50 seconds drew the same screen, byte for byte, while the engine
  answered the accept busy and the client asked again). It is drawn in
  the footer where the refused line goes (6), above the list's head, or
  under the box alone where no list stands, in the note's look
  (`tui-note`):
  - *Its words:* "Accepting offer K…", K the number the offer's choice
    had in the list when Enter took it, 1 the newest (4), kept for the
    accept whatever the list does meanwhile.
  - *Busy:* once the engine has answered it busy and the client asks it
    again (jig's `Progress::Retrying`, its `Retry` `Busy`, `Full` or
    `TableFull`), " the server is busy, trying again" follows the
    ellipsis until its answer: "Accepting offer 1… the server is busy,
    trying again". The client's other retries (a lost exchange, an
    engine not ready) add nothing.
  - *Asked again:* an Enter on the list while it is asked begins the line
    "Already accepting offer K…" instead, until its answer.
  - *Its time:* once a second has passed since it was asked, " · " and
    the time since, as the pane says its diff's loading (10, *Loading
    the diff*): "Accepting offer 1… the server is busy, trying again ·
    12 s".
  - *The root's:* for each accept it keeps K, the wall time it was asked,
    whether the engine answered it busy and whether an Enter came while
    it was asked, told by the client's `Told::Pending` for its key, so the
    terminal and the browser draw the same line
    (`../../pages/chat/README.md`, 1).
- **Its line.** The page keeps the latest sixteen accepts. Once answered,
  their lines draw in the conversation after its entries and cards and
  before the terminal's notes, in sending order. At the bound a newer
  accept takes the oldest one's place, drawing its line once answered.
  Each line is "●" and the TUI's words, in a note's look (`tui-note`):
  - *A landing exit's,* `OfferLanding { task }`: "● You accepted it:
    change TN, TITLE, WAITS.", TITLE the offer's title and WAITS the
    first sentence of its prompt that begins "It ", without "It " and its
    full stop: "● You accepted it: change T15, Retry a short io_uring
    write once, lands after CI, once up to date." Where the prompt has no
    such sentence, "● You accepted it: change TN, TITLE."
  - *Another's,* `OfferStarted { task, after, goals }`: "● You accepted
    HEADLINE: TN, TITLE, is this chat's work.", HEADLINE its exit's
    headline: "● You accepted Hand it over: T16, Retry a short io_uring
    read once, is this chat's work." With `after`, "… is this chat's
    work once change TA lands."
  - *Not kept:* the page's state; a chat opened again draws none, its
    work's cards and the quiet line saying what runs.
- **Its work:** a hand-over or a milestone is the chat's delegate
  (`../../../domain/copies/offers.md`, 3.2 and 3.3), drawn as a
  delegate's card is (`chat.md`, 1, *a card*), with nothing added.
- **The chat's own change:** while `CopyAnswer.change` stands, the quiet
  line's right side begins with "TN · STATE", its task and its state as
  the engine words it: "T15 · landing" (`README.md`, 1, *The quiet
  line*). While the copy's change names an applying repair, it says
  “Repair offer N accepted — applying repair” instead, even without a
  local accept. That offer is no longer a choice in the offer list (4).

## 6. Refused

- **Its words,** the TUI's own, a line above the list's head, in the
  signal's paint (`tui-signal`), until the next accept, the list set
  aside or another screen; where no offer stands, under the box alone.
  PROJECT is the project's name and HEADLINE the offer's exit's headline
  as its choice drew it:

  | `LandRefusal` | The words |
  |---|---|
  | `no_copy` | "Not accepted: this chat holds no copy." |
  | `ended` | "Not accepted: this chat has ended." |
  | `not_requester` | "Not accepted: only the person who started this chat accepts its offers." |
  | `no_offer` | "Not accepted: this chat made no such offer." |
  | `superseded` | "Not accepted: a newer offer replaced it." |
  | `retired` | "Not accepted: the copy moved on since it was offered." |
  | `landing` | "Already accepted: change TC is landing.", the whole line |
  | `landed` | "Not accepted: it has landed." |
  | `not_landed` | "Not accepted: its change ended without landing." |
  | `busy` | "Not accepted: this chat's change TC is still landing." |
  | `head_moved` | "Not accepted: change TC moved since it was offered." |
  | `way_not_exit` | "Not accepted: PROJECT no longer offers HEADLINE." |
  | `recipe_changed` | "Not accepted: PROJECT's HEADLINE changed since it was offered." |
  | `delegate_not_accepted` | "Not accepted: this temper doesn't accept HEADLINE's offers yet." |
  | `started` | "Not accepted: it already started TN." |
  | `words` | "Not accepted: " and the engine's words |

- **Accepted already:** `landing`, `landed` and `not_landed` are an
  offer accepted before, told apart by its change's state as the engine
  reads it (`../../../domain/copies/offers.md`, 3.1): "it has landed"
  only once the change has landed (the user's report of 2026-12-12: an
  offer accepted on the web drew "it has landed" while its change still
  waited to land).
- **Offered again:** where the engine made the offer again, as it now
  stands (`way_not_exit` and `recipe_changed` with `again`;
  `../../../domain/copies/offers.md`, 3.1), the words go on " Here it is
  again, as it is now." and the list comes back with it, even set aside:
  "Not accepted: cowsql's Milestone changed since it was offered. Here
  it is again, as it is now."
- **`CoreRefused`** gives jig's words, as a refused start does today; an
  answer lost, "Not accepted: no answer came."

## 7. Setting them aside

- **"Tell it something else",** Esc, or words typed set the list aside
  until an offer comes whose number is greater than every one standing
  when it was set aside. Words sent meanwhile are the person's message,
  as always.
- **Meanwhile** the quiet line's right side says "an offer stands · ↓
  shows it", or "N offers stand · ↓ shows them" with N in figures
  (`README.md`, 1, *The quiet line*), and ↓ on the empty box brings the
  list back.
- **Its state** is the TUI's, `Tui`'s, as the question set aside is
  (`README.md`, its opening): the chat and the greatest offer number
  standing when it was set aside, for the TUI's run.

## 8. Attending

- **While a chat in a copy is on screen,** the root at its `Chat { task
  }` with its copy read, the TUI's host acts the root's `Act::Attend {
  chat, leave: false }` at once and again every 30 seconds
  (`limits::ATTEND`), the engine's lease being 90
  (`../../../domain/copies/following.md`, 6); as the person leaves it,
  for another screen or by closing the TUI, `Act::Attend { chat, leave:
  true }` once. The root sends the client wire's `Attend { chat, leave
  }`, family FORGE, in the person's own scope. Its answer is not drawn.
- **What it changes** is the engine's `attended`, which the person's
  standing offers read, so that a chat's offers are drawn in the chat
  and not on Needs you while it is attended
  (`../../../domain/copies/following.md`, 7). The terminal's Needs you
  reading it is the following step's
  (`../../../draft/one-door.execution.md`, C5).
- **Its card, inline:** while attended, a card of the chat's waiting for
  its person (`../../../domain/copies/following.md`, 5) is drawn under
  the box as the chat's question is (`chat.md`, 2): its question, its
  line form's choices, the recommended one first, and "Tell it
  something else" for words. Enter on a choice, or the words sent, answers
  the card, its person task's `Answer`, never words in the conversation.
  It stays on Needs you too, one need.

## 9. Closing

Illustrative:

```
Close this chat? Its work goes on, and what it asks comes to you.
  Retry a short io_uring read once · in review
  Read barriers · a milestone · 0 of 3 goals in
❯ 1. Close it
  2. Keep it open
```

- **Offered** on a chat in a copy whatever its work (`README.md`, 2,
  *Offered*); `/start-over` stays a chat's of the old kinds.
- **With live work,** its task's delegates, `/close`'s list asks first:
  its head "Close this chat? Its work goes on, and what it asks comes to
  you."; under it each piece of work, a line two columns in, its title
  as its card's (`chat.md`, 1, *a card*), " · " and its state, the
  `CopyAnswer.started` row's for its task as the engine words it
  (`../../../domain/copies/following.md`, 7), or for a milestone "a
  milestone · L of G goals in" from the row's `milestone`, else its
  card's state; then "Close it" and "Keep it open". With none, the close
  asks as before (`README.md`, 2, *A command's list*).
- **"Close it"** moves every live piece of work to the person with its
  funds and ends the chat, as the person's own close does
  (`../../../domain/copies/README.md`, 5), in one act as `temper ctl`'s
  close of a copy chat sends it: the root's close prepared with every
  delegate's fate Move but a card's, which the chat's cancel ends
  (`Chat::prepare_close`; `../../../domain/copies/README.md`, 5). Then as any close: the
  launchpad, and the notice "Closed TN · TITLE" (`chat.md`, 1,
  *Closing*). The browser's close sheet, which asks each delegate's
  fate, lists no card.

## 10. Its changes, in the pane and the conversation

The copy's changes beside the conversation
(`../../../draft/one-door.execution.md`, C5.4), from the user's design
of 2026-12-05, drawn from the engine's read
(`../../../domain/copies/changes.md`). Illustrative, the pane alone at
half, at 110 columns, dark:

```
Its copy of vsr                               +96 −21
from main at 7c1e2a0 · 3 files changed

  src/io/uring.c                     +41 −9
  src/io/store.c                     +18 −12
● tests/integration/uring_faults.c   +37

The last turn                                     +37
─ tests/integration/uring_faults.c · line 140 ───────
+ static void test_short_write_retried_once(void)
+ {
```

and at all, the body's first rows:

```
Its copy of vsr · from main at 7c1e2a0 · 3 files changed          +96 −21

  src/io/uring.c                     +41 −9
  src/io/store.c                     +18 −12
● tests/integration/uring_faults.c   +37

─ src/io/uring.c · line 210 ───────────────────────────────────────────────
 210       if (cqe->res < 0)
 211           return uring_fail(io, op, cqe->res);
 212 +     /* A short write: resubmit the rest once,
```

- **The pane** of `design-session.md`, 1 holds, on a chat in a copy
  (2), the copy's changes in place of a document: the same side region,
  the same three states Ctrl-o cycles (folded, `Mode::Chat`; half,
  `Mode::Split`; all, `Mode::Draft`), the same Esc folding them, the
  same rule below `HALVES`
  columns, where half shows as all and Ctrl-o goes from folded to all.
  It can show on every chat in a copy, with a change or none; the
  root's `Act::Mode` moves a chat in a copy's mode as an Ask temper
  chat's.
  - *Never by itself* (the user's request of 2026-12-05: "I'd suggest to
    never open the side pane automatically, since it's a bit
    surprising, also during the chat"): only the person's Ctrl-o opens
    it, and Ctrl-o or Esc folds it, on a chat opened again and while
    its agent works alike. The mode is the page's
    (`design-session.md`, 1), so every chat opens folded; what the
    conversation offers instead is a turn's row (*A turn's changes in
    the conversation*, below).
  - *Its keys and its place* are the pane's (`design-session.md`, 1,
    *The pane's keys* and *Its place*): at half Ctrl-Alt-v, Alt-PgDn
    and Alt-PgUp page the copy's changes, the last turn's diff among
    them, while PgUp and PgDn page the conversation; the scroll stays
    as the turn's diff arrives in place of *Loading the diff* or grows
    while the turn works.
- **Its reads,** the root's, `Chat::copy_changes` (2), each the client
  wire's `Read::CopyChanges(CopyChangesRead { task, since, path: none,
  diff })`, family FORGE, in the deployment's scope, as the copy's
  watch is asked:
  - *the base span,* `since: base`, in every state: `diff` false while
    folded, true at half and at all. The root reads no width, and half
    shows as all below `HALVES`; the diff costs no forge read, each
    counted file's sides being read for its counts
    (`../../../domain/copies/changes.md`, 3 and 5).
  - *the turn span,* `since: turn`, in every state: `diff` true at half
    alone; false while folded, for a turn's row (below), and at all,
    where its files alone mark the list.
  - *When:* each span the state wants is read once the watch holds a
    copy; again each time the copy's answer names a `head` or a `base`
    other than the one the span's latest read was asked at; and as the
    state changes, where it wants a span or a diff the span's latest
    read didn't ask. While folded, the turn span is read only once the
    watch holds a copy and as each of the chat's runs ends (its
    `RunEnded` taken into the thread), never as the head moves while a
    run works. No diff is read while folded: the counts alone, until
    Ctrl-o. A turn's row reads none either: nothing is read ahead, since
    a diff can't be read in part yet and diffs can be large (the user,
    2026-12-06).
  - *Each run's:* a turn span's answer that stands (below) and is taken
    while no run of the chat works is the latest ended run's, kept by
    that run's attempt for the page's life (2), the latest such answer
    for an attempt replacing an earlier one; one taken while a run
    works is "This turn, so far" alone. A run that ended before the
    page opened has one only where it is the latest and no run works
    then: the engine keeps the latest turn's span alone
    (`../../../domain/copies/changes.md`, 2).
  - *Which answer stands:* a span's answer is taken from its latest
    read alone. Its `changes` are taken where they name the copy as
    drawn, `to` the copy's `head` and, for the base span, `from` its
    `base`, replacing the ones held; any others are dropped, and the
    ones held stay drawn until a newer one is taken. A `refused` answer
    of the latest read is taken as it comes. A read whose end is
    transient is asked again, as the chat's views are, from 1 s,
    doubling to 30 s; any other end leaves what is held.
  - *A diff on its way:* a span's diff is loading while the span's
    latest read asks a diff and has not ended, asked and not yet
    answered or ended transient and waiting to be asked again, and the
    answer held for the span was taken from a read that asked none, or
    none is held. The root says so for each span
    (`Chat::copy_diff_loading`), for the pane to say it (*Loading the
    diff*, below). An answer held with its diff, for a head or a base
    since moved, stays drawn while the next is read, and the diff is not
    loading meanwhile.
  - *A busy forge* is such an end, never a refusal (the user's report of
    2026-12-05: the pane drew "connector admission busy", the forge
    client's words for its admission full, and read nothing more until
    the head, the base or the state changed): the engine ends a read
    whose forge read was refused busy as busy
    (`../../../domain/copies/changes.md`, 6), so the read is asked again
    as above, what is held staying drawn meanwhile, and the words never
    reach the pane. The fix is the engine's, which knows the error is
    transient, not the terminal's, which would have to read it from
    words meant for a person.
  - *The terminal's alone:* the root makes them where it serves the
    terminal (`Pages::launchpad`, which only the TUI's host enables), as
    it acts `Act::Attend` (8). The browser makes neither, and its chat
    in a copy is unmoved.
- **Its head:**
  - *at half,* "Its copy of NAME" (`tui-name`), NAME as the first line
    names it (3), and at its row's end the whole change's lines, "+A"
    (`tui-added`) and "−R" (`tui-removed`), A and R the sums of the base
    span's counted files, a side with none left out and both where both
    are none. Under it, dim (`tui-hint`), "from BRANCH at BASE · N files
    changed", BRANCH and BASE as the first line has them (3), " from
    BRANCH" left out where no row names the branch; "1 file changed";
    "more than N files changed" where the list has a cut; with no file,
    " · N files changed" left out, as before the base span's answer.
  - *at all,* one line: "Its copy of NAME" (`tui-name`), then " · from
    BRANCH at BASE · N files changed" (`tui-hint`), the counts at its
    end.
  - *its change,* a line under it: while `CopyAnswer.change` stands,
    "In change TN, STATE" (`tui-signal`), STATE the change's `state` as
    the quiet line shows it (5); but while the copy's `state` is
    `landed`, its change landed since its last turn
    (`../../../domain/copies/offers.md`, 7), "Landed in main as TN."
    (`tui-live`) and " The copy moves onto main at its next turn."
    (`tui-hint`), main the BRANCH, else "its branch". Meanwhile the
    files are faint (`tui-faint`) and none is marked.
  - *a replay's conflicts,* a line under those while
    `CopyAnswer.conflicts` holds paths: "Couldn't move onto BRANCH:
    PATHS conflict. The copy stays at BASE." (`tui-signal`), with one
    path "PATH conflicts", PATHS joined as "A and B", "A, B and C";
    BRANCH as above.
  - These lines wrap at the pane's room; a blank row follows them.
- **The files,** the base span's, in its order (path order), one row
  each, never wrapped:
  - *its mark,* two columns: an accent "●" (`tui-turn-mark`) and a space
    where the turn span's answer lists the path, else two spaces;
  - *its path,* then, in one column for the list, three columns after
    its longest path, its counts, "+A −R" (`tui-added`, `tui-removed`, a
    side with none left out, none where both are), or a word in their
    place (`tui-hint`): "binary"; "too long to count", for `cut`; "moved
    from FORMER" for a rename, FORMER the former path, or its last part
    after its last "/" where the whole doesn't fit the row;
  - *too long:* the column is drawn no further than the room its widest
    counts or word leaves; a path that doesn't fit before it, as any
    row longer than the pane, ends in a faint "›" (`tui-faint`) at the
    pane's last column;
  - *the list's cut:* under the rows, "The list stops at PATH: N files
    shown." (`tui-faint`), PATH the answer's `cut`;
  - *no file:* "Nothing changed since BRANCH." (`tui-hint`), BASE where
    no row names the branch;
  - *refused:* the engine's words (`tui-hint`) in the list's place.
- **The last turn,** at half, after a blank row:
  - *its heading,* "The last turn" (`tui-head`), or "This turn, so far"
    while the chat works (its working row active, `working-row.md`,
    1), the turn span's counts at its end as the head's;
  - *its diff* (below), the turn span's; while it loads, *Loading the
    diff* (below) in its place, under the heading, which keeps the
    counts it holds;
  - *no answer held,* while its read is asked or asked again: the
    heading alone, with no counts, and *Loading the diff* under it
    while the diff loads;
  - *no file:* "The last turn changed no file." or "This turn has
    changed no file yet." (`tui-hint`) under the heading;
  - *not known yet,* the turn span refused as
    `../../../domain/copies/changes.md`, 6, 3 words it, "task T's last
    turn is not known yet": no heading, and "The last turn shows from
    the next one." (`tui-hint`). Any other refusal: the heading, and the
    engine's words (`tui-hint`) under it.
- **At all,** the whole change: the head on one line and its lines, the
  files, a blank row, and the base span's diff (below), each hunk's
  lines with a gutter; while it loads, *Loading the diff* (below) in
  its place, after the files' blank row, or after the head's where no
  answer is held. The body scrolls as at all for a draft
  (`design-session.md`, 1, *The body as the state changes*): from its
  first row on entering, PgUp and PgDn, and the pane's keys alike,
  paging it while the box keeps the focus.
- **A diff,** a span's `diff`, skein's unified text
  (`skein/docs/design/runtime/lib-bytes.md`, 1.4):
  - *not drawn:* each file's "---" and "+++" lines, each "@@" line, and
    "\ No newline at end of file";
  - *each hunk opens with a rule* (`tui-hunk-rule`): "─ PATH · line L ",
    then "─" to the pane's end; PATH the file's, from its "+++ b/" line,
    or "--- a/" where the file was removed; L the hunk's first line on
    the new side, the "+L" of its "@@ -l,s +L,S @@"; "removed" in place
    of "line L" where the new side is "/dev/null";
  - *each line,* its mark, a space and its text, never wrapped: "+" and
    its text (`tui-added`) for an added line; "−" (U+2212, for the
    text's "-") and its text (`tui-removed`) for a removed one; a space
    and its text (`tui-hint`) for a context line. A line longer than the
    room ends in a faint "›" (`tui-faint`) at the room's last column;
  - *the gutter, at all:* before the mark, a space, the line's number
    on the new side, right-aligned to the widest in the diff, and a
    space (`tui-faint`); a removed line's is blank, as wide;
  - *what it doesn't show,* a paragraph under the diff (`tui-hint`),
    wrapped: "A has no lines to show here." ("A and B have …", "A, B
    and C have …") for the span's files before the diff's cut whose
    text the diff doesn't hold, binary, cut, or with no line changed;
    then "A moved unchanged." ("A and B moved unchanged.") for its
    renames, which never hold text;
  - *the diff's cut:* "The diff stops in PATH." (`tui-faint`), PATH the
    answer's `diff_cut`; the files after it are not named above.
- **Loading the diff** (the user's finding of 2026-12-06: Ctrl-o on a
  turn's row of two files opened the pane at half with "The last turn
  +237" and nothing under it, at all with the files and nothing under
  them, for the 7.2 s its read took, nothing saying a diff was coming):
  while the span whose diff the state draws, the turn span at half and
  the base span at all, has its diff loading (*Its reads*, *A diff on
  its way*), one row stands in the diff's place.
  - *Its place,* the row the diff's first row will take: at half under
    "The last turn" heading, which keeps the counts it holds; at all
    after the files and their blank row. With no answer held, the rest
    is drawn as before and the row goes where the diff would: under the
    heading alone at half, after the head's blank row at all. A held
    answer that lists no file, or a refusal, has no diff's place: its
    words stand as above, with no such row.
  - *Its words,* "Loading the diff…" (`tui-hint`); from a second after
    the TUI first saw that span's diff loading, "Loading the diff ·
    TIME" (`tui-hint`), TIME in the run's words for a time (`chat.md`,
    1, *The working row*, *Its time*): whole seconds from "1 s" under a
    minute, then whole minutes. As for the working row, the TUI's state
    keeps when it first saw it, until that span's diff no longer loads
    or the pane folds; nothing is stored.
  - *Its tick:* while the row stands, the chat's view ticks at each
    whole second since the TUI first saw that span's diff loading.
  - *Gone with the answer:* the row goes as the diff is drawn, the
    diff's first row on the row it held, so nothing above it moves.
  - *No bar* (the user, 2026-12-06: "never a bar that guesses"): a bar,
    or "N KB so far", needs what has arrived of the answer, and the
    terminal holds none until it is whole. The engine answers once
    every forge read it makes is in (`../../../domain/copies/changes.md`,
    5), and jig's client hands up each read's answer only whole, a
    batch's member as one complete part: the finding's two answers, 14
    KB each, came 33 ms apart after 7.2 s, nothing before them. The
    counts tell how many lines are coming, not how many have come. So
    the time waited, which is true, stands where a bar would.
- **A turn's changes in the conversation** (the user's request of
  2026-12-05: "we should somehow clearly show that diff is available",
  picked as Claude Code and Codex end a turn in their transcripts):
  each run of the chat whose kept answer (*Each run's*, above) lists
  files ends with one row of its own, after its calls and words and
  before its "Worked for" or its end's line (`chat.md`, 1, *a turn's
  time*; `run-end.md`, 1), a blank row before it. Illustrative, at 100
  columns:

  ```
  ± Changed 2 files: chat-files.md +322 −310, chat-files.status.md +4 −4 · Ctrl-o shows them
  ```

  - *Its parts:* "±" (`tui-hint`) in the glyph's column, then "Changed
    N files: " ("Changed 1 file: ") and, for up to three files, each
    file's last path part, after its last "/", with its counts, "+A −R"
    (`tui-added`, `tui-removed`, a side with none left out, none for a
    file not counted), joined by ", "; past three, "Changed N files"
    and the sums of the counted files' counts, "Changed 7 files +912
    −140"; "more than N files" where the list has a cut; then " · Ctrl-o
    shows them" (" · Ctrl-o shows it" for one) (`tui-hint`). The words
    and names are the conversation's own text.
  - *A narrow window:* the row never wraps. Whole where it fits; else
    cut at a name, the names that fit whole with their counts, then
    " …" (`tui-hint`); where not one fits, the unnamed form with the
    sums; then the hint goes; then what still does not fit is cut at
    the window's edge.
  - *Drawn once,* a keyed entry of the conversation scrolling with its
    turn (`chat.md`, 1, *Reading back*), with the run's attempt in its
    key. A run whose answer lists no file, or with no answer kept,
    draws none. The pane's state changes nothing in it.
- **The quiet line** on a chat in a copy, its right side after the
  change's "TN · STATE" (5), in place of the pane's parts of
  `design-session.md`, 1, *The quiet line*:
  - *folded,* with the base span's answer listing files: "N files
    changed · Ctrl-o", one "1 file changed · Ctrl-o", "more than N
    files changed · Ctrl-o" where the list has a cut, while the
    conversation's latest such row (above) is not in view; nothing of
    the pane while it is. In view is read as the host knows it: the
    body follows its end, and no person's words come after the row,
    so a followed body shows it among its last rows; reading back, or
    once the person has written again, it is not; with no row at all,
    not in view. With no file listed, "pane: folded · Ctrl-o opens",
    as for a document;
  - *half,* "pane: half · Alt-PgUp PgDn scroll it · Ctrl-o widens ·
    Esc folds", as for a document;
  - *all,* "since BRANCH · PgUp PgDn scroll · Ctrl-o or Esc folds",
    BASE where no row names the branch;
  - the words of a state in `tui-hint`; narrow, the key's words go
    first, as `design-session.md`, 1, *The quiet line* says.
- **Paints:** `../theme.md`, 2's `tui-added`, `tui-removed`,
  `tui-hunk-rule` and `tui-turn-mark`, the pane's alone.
- **Tests,** focused: the root's, in `temper-client-domain-pages`'s
  tests of the copy (which reads each state makes, in the terminal
  alone, no diff while folded; never opening by itself; the answer
  that stands; each run's kept by its attempt; a span's diff loading
  while its read is asked and while it waits to be asked again, not
  while an answer held with its diff stands); the
  terminal's, in `temper-client-tui`'s tests of the copy, with goldens
  of the three states at 80x24 and 110x32 in both themes from a
  fixture's base and turn answers, and of a turn's row with one, three
  and seven files and in a narrow window; there too, the diff loading
  at half and at all, with counts held and with none, its row gone as
  the answer comes and the diff's first row on it, its time from a
  second on, moving as the clock does, and no diff read while folded
  until Ctrl-o; a busy end asked again, its words never drawn, in
  `temper-client-shell-tui`'s tests of the copy, and there too the
  pane's keys on a long last turn's diff, at half paging the pane and
  leaving the conversation, PgDn still the conversation's, at all
  paging the pane as PgDn does, and the pane's scroll kept as the diff
  arrives and grows.

### 10.1 Files from chat

Handed files aren't changes in the copy. Under the handing reply, each
has a line `File from chat: NAME · SIZE — /files to save`. These files
are kept until the chat closes or the oldest drops; a file seen to drop
on this page says `no longer kept`. A reopened page draws the kept list
alone. The chat's copy answer identifies both the file and the run that
handed it (`../../../domain/copies/files.md`, 4.2). A sent file is the
chat's to look at and may be lost, not a permanent document.

`/files` (`README.md`, 2) opens a separate pane, `Files from chat`;
arrival alone opens nothing. List kept files newest first by number,
name and size, never their contents. Start on the newest; arrivals keep
the selection by number. If that number drops, show `No longer kept`:
Enter saves nothing until the person moves to a kept one. With none,
`No files from this chat yet`. The hint is `↑ ↓ select · Enter saves ·
Esc returns to chat`. The pane owns no part of the diff's keys, state
or scroll; leaving it restores the composer draft and caret.

Enter downloads the selected number (`../../pages/chat/files.md`, 3),
one at a time. While it runs, show `Saving NAME…`; if it fails, show
`Not saved: NAME — WHY` in the same place. Once the file is verified and
written, show `Saved: PATH` on the quiet line as a six-second notice
(`README.md`, 1, *The notice*). Esc leaves the pane, not the save or its
notice; the chat shows the progress or result too (`../host.md`, 1).

## 11. Open questions

- **The accepted lines** (5) are the page's state, so a chat opened again
  doesn't draw them. Default: as they are, until the chat's timeline
  holds its work's events, the following step's
  (`../../../draft/one-door.execution.md`, C5).
- **The landing branch** of a repository no forge row names, a
  playground's, is left out of the first line (3). Default: left out,
  until a read names it.
- **A landed change after the replay** keeps its line "In change TN,
  landed" under the pane's head (10) while `CopyAnswer.change` stands,
  as the quiet line keeps "TN · landed" (5), until the engine names the
  chat's next change. Default: as it is, until the user asks otherwise
  on a recorded frame.

## 12. Later

- **The pane's foot at all:** a last row saying what follows the rows in
  view, "↓ N more lines here, then FILE", as the user's mock of
  2026-12-05 draws it. The pane at all (10) is drawn without it: the
  row needs the body's rows in view, which skein's screen doesn't report
  yet (`skein/docs/design/ui/screen.md`, 10). Default: left out until
  skein's screen reports what is in view; the user, 2026-12-05.
- **A diff read ahead,** its first pages read as a turn's row arrives
  (the user's suggestion of 2026-12-06), so that Ctrl-o finds some of it
  held. Default: read at Ctrl-o alone (10, *Its reads*), until a span's
  diff can be read in part, by a page or a file, since diffs can be
  large; the user, 2026-12-06.
- **The diff's progress as a bar** (10, *Loading the diff*): once the
  terminal can tell what has arrived of a read's answer against a
  total, the engine answering a diff in parts or jig's client telling a
  read's bytes in flight with their length. Default: the time waited.

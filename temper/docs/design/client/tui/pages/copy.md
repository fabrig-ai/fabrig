# A chat in its own copy

The terminal's chat in its own copy of the repository
(`../../../draft/one-door.md`, 3.1, 3.2 and 4; the engine's
`../../../domain/copies/README.md`), the first of the terminal's steps
(`../../../draft/one-door.execution.md`, C5), from the user's own design
of 2026-12-01: the launchpad's box starts one, its first line says what
it is and how it ends, its standing offers stand under the box as a
question's choices do, Enter accepts one, and a close moves its work to
its person. It is drawn as a chat is (`chat.md`), with what this
document adds; a chat of the old kinds, an Ask temper chat, a design
session and a talk are drawn as before. The root's part is asked by the
TUI alone, as the launchpad's is (`launchpad.md`, 2, *Asked by the TUI
alone*): the browser keeps its chats until its own step. Every frame
below is illustrative: its words and look are refined on the recording
(`../../../draft/tui.md`, section 5).

## 1. Starting one

- **The launchpad's box** with a project: Enter on words that are no
  command starts a chat in its own copy of the root's project's
  repository: the root's `Act::StartCopyChat`, which sends the client
  wire's `StartWork { project, command: chat, way: none, words, budget:
  as_allowed { cap: none }, llm }`, family FORGE, keyed as every act of
  the root's is. The engine runs the project's `[chat]`, or the stock's
  (`../../../domain/copies/README.md`, 6; `../../../protocol/way-file.md`,
  6.1). `llm` is the model, effort and speed the launchpad's picker holds where
  the person chose one there (`README.md`, 2, *Offered*: `/model`,
  `/effort` and `/speed` on the launchpad), else none. No budget is asked: the chat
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
- **`/new`** goes to the launchpad as before, so that its box's first
  words start the next chat (`../../../draft/one-door.md`, 3.2).
- **With no project** the box takes commands alone, as before
  (`launchpad.md`, 7, *No project yet*).
- **The other starts:** `/ask` and `/ask WORDS` ask Ask temper; `/talk`
  talks with a role; `/draft` starts a design session until the chat's
  documents replace it (`../../../draft/one-door.execution.md`, C5, its
  second step). `/change` goes: from Start, from `/`'s list and
  `/help`'s note, with its words and its place not yet started; typed,
  it is a name the TUI doesn't offer (`README.md`, 2, *Offered*).
- **Asked by the TUI alone:** only the TUI's host acts
  `Act::StartCopyChat`; the browser's Home keeps asking Ask temper.

## 2. Its reads in the root

- **Its copy:** given the launchpad (`Pages::enable_launchpad`, the TUI
  alone), the root's `Chat { task }` page watches its chat's copy, the
  client wire's `Watch::Copy(CopySubject { task })`, family FORGE, as
  `temper ctl task show --until offered` does. Its answer,
  `CopyAnswer`, is delivered again as the copy, its offers and its work
  move (`../../../domain/copies/following.md`, 7). `Chat::copy` reads
  it: unknown until the watch answers; none where the engine answers
  that the chat holds no copy; else the answer.
- **A chat in a copy** is one whose watch answered a copy: everything
  below stands on such a chat alone, and while the watch is unknown the
  chat is drawn as before. The browser's chat page, never given the
  launchpad, watches no copy.
- **Its accepts:** the page keeps each accept it sent (5), the offer as
  it stood and its exit beside it, and its answer, for the page's life,
  in the order sent; nothing is stored (`Chat::accepts`).

## 3. Its first line

Illustrative, at 80 columns:

```
A chat with its own copy of cowsql, from main at 3f9c2a1. When it's ready: Land
what you and the agent made · Hand it over · Start a milestone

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
❯ 1. Land what you and the agent made · Retry a short io_uring write once        opens its change
     Land this? It lands after CI, once up to date.
  2. Tell it something else
```

- **Which:** every standing offer of the copy, the landing exit's
  `CopyAnswer.offer` and the others' `CopyAnswer.offers`
  (`../../../domain/copies/offers.md`, 2), newest first: the greatest
  number first.
- **Where:** an options menu in the region `tui-list` under the box, as
  the chat's question's is (`chat.md`, 2), while the box is empty, no
  other list stands and the person hasn't set it aside (7). The chat's
  question comes first: while its list stands, the offers' doesn't.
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
  asked, Enter on the list sends nothing more; an Enter after its
  answer is another accept, with a key of its own.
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
  line*).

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
  | `landed` | "Not accepted: it has landed." |
  | `busy` | "Not accepted: this chat's change TC is still landing." |
  | `head_moved` | "Not accepted: change TC moved since it was offered." |
  | `way_not_exit` | "Not accepted: PROJECT no longer offers HEADLINE." |
  | `recipe_changed` | "Not accepted: PROJECT's HEADLINE changed since it was offered." |
  | `delegate_not_accepted` | "Not accepted: this temper doesn't accept HEADLINE's offers yet." |
  | `started` | "Not accepted: it already started TN." |
  | `words` | "Not accepted: " and the engine's words |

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
  delegate's fate Move (`Chat::prepare_close`). Then as any close: the
  launchpad, and the notice "Closed TN · TITLE" (`chat.md`, 1,
  *Closing*). The browser's close sheet, which asks each delegate's
  fate, is unchanged.

## 10. Open questions

- **The accepted lines** (5) are the page's state, so a chat opened again
  doesn't draw them. Default: as they are, until the chat's timeline
  holds its work's events, the following step's
  (`../../../draft/one-door.execution.md`, C5).
- **The landing branch** of a repository no forge row names, a
  playground's, is left out of the first line (3). Default: left out,
  until a read names it.

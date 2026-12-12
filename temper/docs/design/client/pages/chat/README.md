# A chat

## 1. Its frame

- **One layout for every chat** (the greenfield mock's `chat.html`): every
  chat and `NewChat` take the layout of Ask temper's page
  (`temper-session`; `../ask-temper.md`, 1, *Ask temper's page*). The rail stays
  on every chat: the user's choice in `configure-chat-in-settings`, which
  supersedes the mock's rail-less chat. On a phone, at 760 px or less, rail
  and tab bar go, but for the rail's night switch, at the chat's bar's right
  (`../../view-navigation.md`, 1), and the tab bar of Ask temper's page and of an Ask temper chat, the
  phone's Ask tab (`../ask-temper.md`, 1, *Ask temper's page*). A chat differs from an Ask temper chat only in its path: a
  chat's path is "Chats /", "‹" on a phone a
  link to `Chats`; an Ask temper chat's is "Ask temper /", "‹" on a
  phone a link to `Ask { project }`, the rail's "Ask temper" current.
  The path names no project, which the rail's switcher names, in a
  browser and in the terminal alike (the look request `chat-path`,
  2026-11-12); `NewChat`'s is a chat's (2). Ask temper's page before its
  first message keeps its own path, PROJECT (`../ask-temper.md`, 1), and
  an agent's page its lineage (`../task.md`); the browser's terminal look
  keeps "✦ PROJECT /", having no rail (`terminal.md`, 1, *The top line*).
- **A chat's bar** holds its path, its level-1 heading named "TN · TITLE", the
  chat's task number and its title, whole (*A chat's name*, below), and at its
  right, in this order:
  1. *Its number:* "T4", the same pixels as the mock's `.byline`. The browser
     alone draws it, as the terminal's heading says it; on a phone it goes.
     The model and effort are the composer's, and the account leaves the bar
     (`composer.md`, 1, *The work's account and model*). An Ask temper chat's is a chat's,
     then " · Ask temper", in the look of its tag in Chats.
  2. *Start over,* on an Ask temper chat alone, with or without a document
     (`document.md`, 1, *The bar*). No chat's bar draws "Start goal…" or a
     goal's link (`../goal.md`, 3).
  3. *Rename, Pause or Resume, and Close,* while allowed, each quiet and
     small. The mock has none of them; they are the only way to name, pause
     or end a chat on the web (*Renaming a chat*, below).
  4. *The view group,* "The draft": Chat, Split and Draft, at the bar's far
     right, on an Ask temper chat, which has a document or offers one
     (`document.md`, 1, *The bar*), so that it stands in one place through
     the chat: at rest, working, and in each mode with or without a
     document. Measured at 1366 px, it stays at 1119 to 1342 px.
  5. *Its own spend,* "N spent · of B", in the view and hidden in the
     browser.

  The bar's right part is a flex row. It draws no status: the chat's status
  is its status line, above the composer (*Its status line*, below), so that
  no word of it moves the bar (the look request `chat-bar`, 2026-11-12).
- **Its status line** (the look request `chat-bar`): a status, named its
  words, at the head of the composer's form, above its text area, at the
  composer's column, drawn whenever the composer is, so that nothing under
  it moves: "✦", then the chat's status (*A chat's status*, below), with
  "Writing" said "Working" as the terminal's running line says it
  (`terminal.md`, 1, *The running line*). At rest "✦ waiting on your words",
  the star faint and still. While the chat works, the status the browser
  draws working dots for (`conversation.md`, 1, *While it works*), "✦ Working",
  the star pulsing with the dots' animation and the line marked working.
  While it waits on its delegates, the line says what it waits on whole,
  as the TUI's waiting row says it (`../../tui/pages/waiting.md`, 3, *The
  line*; the user, 2026-12-06), the star still: "✦ Waiting on a
  milestone: Agents judge; mechanics wait and prove · Running · 2 min",
  its time ticking as the view's times do (`../../view.md`, 6); where
  its width runs out its title alone is cut, the lead, state and time
  kept, and its name keeps the whole words. It names no key.
  "Waiting for you", "Waiting for an account",
  "Paused", "Held", "Held: …" and "Cannot start yet" take the line in jig's
  words, as the bar had them, the star still. It has no colour of its own:
  `.state-needs` is gone with the bar's status. A chat that has ended draws
  no composer and no line: its end's line says it, with its time
  (`../../root.md`, 1.6, *Closed ends on one line*). `NewChat` and `Ask`,
  before a chat exists, draw none. On a phone it keeps the composer's
  width. The terminal shell prints it as a line before the composer; the
  browser's terminal look keeps its own running line (`terminal.md`, 1).
  Its look is `../../web/look.md`'s, *A chat's status line*.
- **A chat in its own copy** (`../../../draft/ways-only.md`, 5.1; the
  engine's `../../../domain/copies/README.md`): the page watches every
  chat's copy, in a browser as in the terminal (`../../tui/pages/copy.md`,
  2), and a chat whose watch answered a copy draws its standing offers, so
  that a person starts work from the web by accepting one. Until the user's
  design of the web's chat (`../../../draft/one-door.md`, 8.2), they are
  drawn plainly, in the page's existing looks, with the terminal's words:
  - *Where:* a list, a region named "Offers", under the conversation and
    above the status line, while an offer stands; nothing while none does,
    or while the watch is unknown or answered no copy.
  - *Which and in what order:* the terminal's (`../../tui/pages/copy.md`,
    4, *Which*); each offer one row: its exit's headline, " · " and its
    title, as the terminal words its choice (*An offer, one choice*), its
    prompt under it as the engine words it, and a button "Accept".
  - *Accept* acts the root's `Act::AcceptOffer { offer }`, as Enter does in
    the terminal (`../../tui/pages/copy.md`, 5): one keyed request, no
    budget asked, every Accept disabled while an accept is out.
  - *While it is asked,* the line under the list says so at once, in the
    terminal's words, its busy words and its time included
    (`../../tui/pages/copy.md`, 5, *While it is asked*). Every Accept
    stays disabled meanwhile, so the web has no second accept to tell of.
  - *Its answer,* a line under the list, until the next accept or another
    page: an accept's line or a refusal's, in the terminal's words without
    its "●" (`../../tui/pages/copy.md`, 5, *Its line*, and 6, the offer
    drawn again where the engine made it again). The work an accept starts
    is the chat's delegate, drawn as a delegate's card is (`../../view.md`,
    5).
  - *An accepted repair:* in the same place as the accept's line,
    “Repair offer N accepted — applying repair” from the copy watch,
    including when it was accepted on another device. Its Accept button
    is gone. This is not a landing; the line leaves when the update settles.
  - *Its cards:* each card of the chat's waiting for its person
    (`../../../domain/copies/following.md`, 5), in a region named "Asks
    you" above "Offers", drawn as Needs you draws a person task in words
    (`../needs-you.md`, 1), its recommended choice first, with its acts,
    which answer the card, never words in the conversation; nothing while
    none waits. It stays on Needs you too, one need.
  - *Not drawn on the web:* the terminal's first line, its list's keys and
    "Tell it something else", setting the list aside, and attending.
  - *Its files,* sent from the composer and handed by the chat: their
    state and the browser's mechanics, `files.md`; what the page draws of
    them is the user's later design (its 7).
- **A chat's heading is short** (the request `chat-title`): it shows its
  title's short form, which a browser draws alone and the terminal after
  "TN · ". The short form is worked out in the view, in one function
  (`pages/chat.rs`):
  - *its words:* the title from its first character that isn't white space
    (a space, a tab, a carriage return or a line feed), up to its first line
    feed or through its first sentence's end, whichever comes first, with the
    white space at its end dropped. A sentence ends at a `.`, `!` or `?`
    followed by white space or by the title's end, so a `.` inside a word
    ("`../README.md`", "lib.rs") ends none;
  - *its length:* at most 72 characters, counted as Unicode scalar values.
    Past that, it is cut on a word: the words before the last space or tab
    within its first 72 characters, with any `,`, `;`, `:` and white space at
    their end dropped, then "…", so that the heading is at most 72 characters.
    Where that leaves no words, a first word of more than 71 characters, it is
    cut within it after its 71st character;
  - *the whole title* stays in the heading's name, "TN · TITLE", and where
    the short form isn't the whole title it is the heading's hint as well,
    which a browser shows on hover (`skein/docs/design/ui/tree.md`, 1.2); a title
    shown whole has no hint. The person's message, the task card and the stored title keep it
    whole. Only a chat's heading is short: an agent's page keeps "TN ·
    TITLE" whole.

  The path yields to the right part: the crumbs take `flex: 1 1 320px`, so
  the right part keeps the bar's row while the path has 320 px, and the
  heading's ellipsis takes up the rest. The trail inside them keeps one
  line at its own width (`flex: none; white-space: nowrap`), so that it
  is the heading that shrinks, never the trail that breaks: at 1366 and
  1440 px, the rail open, the bar is one line (the look request
  `chat-path`). Below about 1100 px the row wraps, and a
  phone keeps the heading above the controls.
- **A chat's name** (the look request `chat-names`; the user's request
  of 2026-12-06): a chat has one title, and renaming it changes it. The
  title is jig's: the name its person gave it where there is one, else
  its first message's first line, the only words a chip, a line or any
  read names a task by (`jig/docs/design/domain/tasks/README.md`, 3, *Its
  title*). So wherever the client names a chat, in the browser, the
  terminal and `temper ctl` alike, it shows the title it reads, and no
  page chooses between a name and a first line: none reads a name. Each
  line cuts the title as it cuts any (`../shared-behaviour.md`, 1, *A
  task's title on a line*), and the chat bar's heading cuts it as *A
  chat's heading is short* says, a renamed chat's as any: a name holding
  a sentence's end is cut there, its hint giving it whole (decided for
  the user, 2026-12-06, so that one rule cuts every title and every
  unnamed chat keeps its heading). The chat's first message and its
  brief keep their words whole, where they are the words themselves.
- **Renaming a chat** (the request: "The web's chat heading offers
  Rename, as the rail does for a project"; `../../view-navigation.md`, 1,
  *Rename*): "Rename" on the chat's bar, before Pause or Resume, offered
  while the chat is live, the person signed in is its requester and its
  document allows them `Amend`, since jig gives a name to its requester
  alone (`jig/docs/design/domain/tasks/changes.md`, 1, *A name*); never on a
  talk.
  - *Pressed,* the heading is the form, and "Rename" leaves the bar while
    it is open: the name's field, filling the heading's place, its value
    the heading's short form of the chat's title, for every chat,
    renamed or not, since no read says which, the
    focus on it, then "Save", primary and small. The field's Enter or
    "Save" sends jig's `Amend` of the chat with its name alone and no
    revision, the words without the spaces at their ends, the reason
    "Chat renamed", the form's acts disabled while it is out. Escape
    closes the form and sends nothing: the form's "Cancel" names it
    (skein's `ui/README.md`, 6.1), which the terminal shows and the
    browser's sheet hides. An empty name, or one unchanged, sends nothing
    and closes the form. Its words are kept within the name's bound, 256
    bytes.
  - *Answered* amended, the form closes and the chat's chip brings the
    new title wherever it shows; refused, the form stays and says why under
    its field, the refusal in the view's words (`chats::outcome_text`). A
    closed form leaves the focus on the composer.
  - *Its state,* the root's, one for both shells: the rename, at most
    one, with its project, its chat, its words and the words it opened
    with; its request, with its key; its refusal. A move to another
    address closes it, and its answer then changes nothing. The TUI's
    `/rename` opens the same rename, the box holding its words
    (`../../tui/pages/chat.md`, 1, *Renaming*).
- **A person's pause** is a chat held by a placed hold of that person's own,
  mode Stop, over the chat's own subtree: the chip's hold names it, not lifted,
  its owner the party reading (jig's `client/domain/contract/documents.md`, 6),
  whatever its reason. Nothing else is a pause: a hold of another's, of a task
  above it, or of another mode or scope says "Held", with its card and why, and
  has no "Resume": the card keeps its acts.
  - "Pause" is `Ask::Stop`, with the reason "Paused from the web" (jig's
    `domain/tasks/lifecycle-holds.md`, 2), while Stop is allowed and the chat
    isn't paused.
    "Resume" takes its place on a paused chat where Release is allowed, and is
    `Ask::Release` naming the hold's revision. Each is sent at once (`../../root.md`, 1.6). The
    status says it happened: an accepted Pause or Resume draws no status under
    the conversation; a refusal says why there.
  - **Sending resumes.** A message to a paused chat, where Release is allowed,
    is one act: `Ask::Compound` of its `Message`, then a `Release` naming the
    hold's revision (jig's `client/domain/contract/requests.md`, 4; jig's
    `domain/tasks/changes.md`: no message releases a task, and words to a
    task its party stopped come with a release). The composer's hint says so
    while it is paused, "Sending resumes this chat.", in place of its usual
    words. It commits whole or not at all: a refusal, the hold's revision moved
    or the words refused, leaves the chat paused and nothing in its inbox, and
    the composer says why as for a lone message. Any other chat's message is a
    lone `Message`.
  - An agent's task's Pause and Resume are these acts (`../task.md`, 4); a message to it
    resumes nothing (`../../README.md`, section 5).
- **A chat's status,** on its status line and on its line of the Chats
  page, is jig's, narrowed as the mockups' "Where each value comes
  from" says. While it waits on its delegates (on them, or on news with
  live ones), it says what it waits on, in place of jig's "waiting on N
  delegates", which a goal's header and a task's page keep
  (`../goal.md`, 2; `../task.md`): on its status line the line
  (`../../tui/pages/waiting.md`, 3, *The line*), on its line of the
  Chats page and its row on Home a row's state ("waiting on a goal",
  "waiting on 3", `../../tui/pages/waiting.md`, 3, *A row's state*). On
  the chat page, the delegated tasks' documents reconcile the count
  while deliveries catch up (`Chat::waited`, `../../tui/pages/waiting.md`,
  3, *Live*): a delegate still running counts until its
  final document arrives, one the chat requested counts once its
  document says it is live, and an ended one no longer counts even if
  the chat's document still lists it. It says "waiting on
  your words" while it waits on news and its wake policy wakes it on
  words (its document's `wake`), from
  the person signed in, who requested it; jig's word otherwise. While
  a question a delegate asked it waits in the person's inbox, jig's wait
  is on the person, before its delegates, and it says "Waiting for
  you". A line of the chats page reads the same wake policy, from its
  chip's (`OwnerChipDetails`' `wake`), and says "waiting on your words"
  as the status line does: a chat at rest after its reply, which only its
  person's words or Close move on (jig's `domain/tasks/lifecycle-endings.md`, 2). A
  chat whose host refuses its start says jig's "Cannot start yet", and
  the feedback above its composer says why (below); a line of the Chats page holds
  no run wait, so it is never refused, and says jig's word for its
  stage (jig's `client/domain/client/helpers.md`, 6). A chat held on a
  configured bound (jig's `Exceeded` hold) says jig's phrase for that
  hold, as its hold card does: "Held: the model's reasoning went past
  its configured allowance of 2048 bytes". A chat the person paused says
  "Paused", on its status line and on its line on Chats and on Home (1, *A person's
  pause*). Any other hold says jig's "Held", and the chat's page says why.
  An ended chat's line on Chats says "Closed", with no time; its page draws
  no status line, its end's line saying it.

## 2. A new chat

- **A new chat** (the greenfield mock's `chat.html?id=new`): `NewChat`,
  at `/chats/new`, for the open project, starts a chat in its own copy
  of the project's home repository (`../../../draft/ways-only.md`, 5.1), the
  terminal's launchpad's chat (`../../tui/pages/copy.md`, 1). The domain's
  `Chats` state holds its words and start, and `NewChat` opens that state
  with the page's watches, so that `Act::StartChat`, `Act::ChatWords` and
  `Act::Suggest` are the page's, as they are Ask temper's page's. On
  `NewChat`, `Act::StartChat` sends the client wire's `StartChat { project,
  words, budget: as_allowed { cap: none }, llm }`, the request the
  launchpad's `Act::StartCopyChat` sends, `llm` the composer's picker's
  choice where the person made one; no chat of a template starts here. A
  query after the path, `?draft=1` among them, is dropped. On the layout
  every chat takes:
  - *Its bar:* the path "Chats /", naming no project (1, *One layout for
    every chat*), "‹" on a phone a link to `Chats`, and the level-1
    heading "New chat", in the playground's start too.
  - *In the thread,* centred, `.meta-line`: "Say what you want; the agent
    works in OWNER/NAME.", OWNER/NAME the project's home repository, read as
    Home reads it; or, with none, "PROJECT has no repository yet, so a chat
    can't start here.", the engine refusing the start (`../../../domain/copies/README.md`, 2).
  - *The composer,* the session's: its name and placeholder "What do you
    want done?", focused as the page opens, the hint "Enter sends ·
    Shift+Enter for a new line". There is no "Start" button: the send arrow
    is the act, grey while the words are empty or the composer cannot send.
    Sent, while it is out, the arrow is disabled and the words stay; made,
    `Started { task }`, `Chat { task }` opens in place of this address;
    refused, `WorkRefused`'s engine words or `CoreRefused`'s jig words stay
    under the composer, the words kept.
  - *With no usable model,* "No model yet · Connect a model" sits above the
    composer (`../accounts-words.md`, 1).
  - *The playground's context* (`../welcome.md`, 2): its line draws above `.meta-line`. Tour requests belong to the panel, not to this composer. With a tourless story only, its cues draw as `.starters` below it.
- **A suggested request** (`chats.html`) starts a chat in its own copy with
  the cue's words as its first words, as the composer's send does: one
  act, one `StartChat` (`../../root.md`, 1.6), the suggestions and the send
  disabled while it is pending. The engine puts those words in the chat's
  brief, and the scripted model finds the cue there
  (`../../../protocol/setup/playground.md`, 4), so the chat plays the cue's
  script; the composer's text is left as it was.
- **Words from How work runs** (`../settings-workflow.md`, 1, *Your own*
  and *Edits*): "Describe a way" and a way's "Change" hold their words
  with the page's project and show `NewChat`. Once `NewChat` is the
  address and the open project is that project, the domain writes the
  words into the `Chats` state's composer, replacing what it held, the
  caret at their end, and sends nothing: the person finishes and sends
  them, and the send is the composer's own. Another page opening before
  `NewChat` does, a return through the history among them, drops them,
  as Ask temper's held words are dropped. The act is offered, and the
  domain takes it, only where the project has a home repository, as the
  thread's `.meta-line` reads it.

## 3. Open questions on its frame

- **The chat heading's rendered look** (`../README.md`; the request `chat-title`):
  temper/ui compares the request's page and named states with the shipped
  view after landing, at 1440, 1000 and 420 px, including open disclosures
  and menus (`../../web/look-requests.md`, section 4). Default: the focused
  short-title and heading tables; they establish no rendered equality.
- **A model-written chat title** (`../README.md`): a later request may replace the
  first-sentence short form. Default: derive the heading in the view and
  keep the stored title whole, as the `chat-title` request asks for now.
- **Taking a name away** (1, *Renaming a chat*): jig offers none, so a
  named chat's title never goes back to its first words. Default:
  none; a later request may add one.

## 4. Open questions on a new chat

None.

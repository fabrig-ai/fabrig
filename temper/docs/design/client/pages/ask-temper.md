# Ask temper

## 1. The page

- **The first chat** (`../../draft/ask-temper.md`, section 9;
  `../../draft/configuring.md`, 5.1): the rail's "Ask temper" and the tab
  bar's "Ask", named "Ask temper", open it (`../view-navigation.md`, 1):
  the person's newest Ask temper chat open in the project, as `Chats`
  reads them, or else `Ask { project }` (1). Home's steps offer no route
  of their own to it (`home-to-begin.md`, 1). The chat starts with the person's own words, typed,
  or one of the opening's two questions pressed, its words sent as theirs
  (the look request `ask-opening`, the user, 2026-12-06); temper never
  starts it with words of its own. Neither Settings nor the Chats page makes the offer.
- **Ask temper's page** (the mock's `chat.html?id=new&configure=1`, in
  the project's frame, out of Settings as the look request
  `ask-temper-place` places it; `../../draft/ask-temper.md`, section 9):
  `Ask { project }`, at `/projects/<project>/ask`, through no Settings, so
  that it reads as asking temper itself and not as one more chat or a
  setting. It opens that project as `Home` does; with no
  such project in `me` it says what `Home` says. Each main of this
  layout (`temper-session`) is the page's height, in this order:
  - *Its top bar:* the path, a navigation named "Where": on a wide page
    PROJECT, a link to `Home`, followed by "/", then the level-1 heading
    "Ask temper", the page's title too; on a phone "‹", a link named
    "Home", alone before the heading. With a composer its bar names no
    model: what the chat's runs use is the picker's,
    under its composer (`chat/composer.md`, 1, *The work's account and model*): on an
    Ask temper chat, what its next run takes, as any chat's; with no chat
    yet, what one would, template 5's `resolved_default` in `me` (`accounts-words.md`, 1), and a
    choice made here is the chat's when it starts. It never sets one LLM
    provider's account beside another's model; with no usable account the
    composer says what `accounts-words.md`, 1 says then, and there is no picker.
  - *The conversation,* a region named "Conversation", its opening a
    line and two questions, centred in the column as New chat's opening
    is, with no kicker and no heading. It reads nothing of the project's
    ways: a project's ways are files of its `.temper/`, which How work
    runs draws (`settings-workflow.md`, 1), and this page is where temper
    explains and configures itself (the look request `ask-opening`, the
    user, 2026-12-06). In this order:
    - *the line,* centred, 15 pixels, in ink-2: "Ask how temper works, or
      tell it how to set itself up for PROJECT.", PROJECT the project's
      name. A long name wraps it, still centred.
    - *the questions,* a list named "Suggested questions" under the line:
      two cards side by side, at most 600 pixels together, each a button
      in the look of Home's tiles (`home.md`, 1, *Its tiles*): an
      18-pixel icon on a 32-pixel square in the request's blue or teal,
      after the way tags of places 1 and 3 (`work.md`, 1), the question
      at 500 in ink, and a muted line under it. A card's hint is
      "Sends: " and the words it sends:
      - "How does temper work?": a question mark on the blue; its line
        "Its path from your ask to main, briefly."; it sends "Briefly,
        how does temper work, from my ask to main?".
      - "What can I configure here?": sliders on the teal; its line "What
        temper changes for you, and what lives in .temper/."; it sends
        "What can I configure through you, and what is set in PROJECT's
        .temper/ files instead?", PROJECT the project's name.

      Pressed, a question starts the chat as "Send" does (below), its
      words the first message, the person's own, shown in the chat as any
      other; the composer's words are neither sent nor changed. Both are
      disabled while "Send" can't start a chat (no template 5, or a start
      out), their words faint and with no hover. Hovered, a card's ground
      is the hover's, as a Home tile's is. At night the squares take the
      way tags' night colours of places 1 and 3, and the cards no shadow.

    On a phone, under 760 pixels, the cards stack, one a row, the
    column's width. The terminal prints the line, then the two questions
    as New chat's suggested requests print there, each pressed as a
    button. The opening goes after a first message, as the chat it starts
    opens in its place.
  - *The composer,* a form named "Ask temper", at the
    foot, focused as the page opens: its text area "Ask temper, or tell it
    how you work", that its placeholder too, its text 14
    pixels in from the composer's edge; "Send", the send arrow on ink in a rounded
    square, grey while disabled, which it is while the text is empty;
    under it the chat page's hint, "Enter sends · Shift+Enter for a
    new line". Its picker is on that row, as a chat's: a choice there is this
    chat's alone, and Ask temper's models, charter 11's, stay a setting
    (`settings.md`, 2), which this chat can change. On a
    phone the frame's top bar goes, and with it the model's line and the
    composer's hint, as the configure-chat look request draws it. The tab
    bar stays: this is the phone's Ask tab (`../../draft/surfaces.md`, section
    10), so its tabs close the page under the composer, "Ask" current, the
    composer and its picker standing wholly over them, as on Home (`../view-navigation.md`, 1):
    the four tabs, or while To begin shows its three, "Home", "Ask" and
    "Deployment" (`home-to-begin.md`, 1). An Ask temper chat
    keeps them so too; any other chat draws none on a phone. The night
    switch stands at the bar's right (`../view-navigation.md`, 1).

  The conversation and the composer's foot each keep a scrollbar's gutter
  on both edges and hold one column, at most 720 pixels and centred, so
  that the opening, a chat's turns and the composer share their edges
  whether or not the conversation scrolls, in every mode, the column
  shifted by half a scrollbar where the platform's scrollbars take room. On
  a phone
  neither keeps a gutter and both stand 16 pixels in, the conversation
  scrolling with no scrollbar drawn. At 1366 by 680 the opening and the
  composer show with no scrolling.

  "Send" starts the chat, its words the first message: one act, one
  request (`../root.md`, 1.6), from template 5 (`../../protocol/configuration/stock.md`),
  with its own models, while `me` lists it among the project's templates.
  With none it falls back to no other template: "Send" stays disabled,
  and under the composer "Ask temper isn't set up in this project."; nor
  do the rail and the tab bar offer it (`../view-navigation.md`, 1). While it is out, "Send" is
  disabled and the words stay; made, the chat's page opens: it is a chat
  like any other there; refused, jig's words stay under the composer, the
  words kept. A question pressed is the same act with its words in
  place of the composer's: one request, the same template, model and
  refusal, its refusal under the composer, the composer's own words left
  as they were. The chat names no repository.
  How work runs writes no words here: its "Describe a way", "Change" and
  "+ A rule" open a new chat in the project's own copy
  (`settings-workflow.md`, 1).
- **temper's own way,** the stock page `how-temper-builds-temper`
  (`../../protocol/documentation.md`, 2.2), has no way in from this page
  (the look request `ask-temper-ways`, the user, 2026-11-08): the client
  neither compiles it in nor draws it beside the page; it stays among
  temper's pages, which Ask temper reads (`../../domain/agent/agents.md`, 1).
  Where else it is reached from is `../../draft/own-way.md`'s.
- **An Ask temper chat** is a chat whose chip's executor is the charter
  of template 5 as `me` lists it. In `Chats` it is listed
  with the others, tagged "Ask temper". Its `Chat { task }`, opened from
  there, from its start, from the rail's "Ask temper" or from its
  proposal's review (`settings.md`, 2), has this layout: the same top bar, its path
  "Ask temper /", naming no project, which the rail's switcher names
  (`chat/README.md`, 1, *One layout for every chat*), "‹" on a phone a link named "Ask temper" to
  `Ask { project }`, its heading the chat's number and title as a chat's
  is, then its number and " · Ask temper", its status, its spend, Pause
  or Resume, and Close; the conversation as a chat's in place of the
  starters; the composer of this layout, its text area "Message" as a
  chat's, and none on an ended chat; the rail's "Ask temper" and the tab
  bar's "Ask" are current. Its address stays `/chats/<task>`. A chat in its own copy has the ordinary chat page.
- **The hand-off** (`../../draft/project-as-code.md`, 8;
  `../../draft/one-door.md`, 3.4): a change to a project's `.temper/` is a
  chat's, in the project's own copy, which writes it and offers it to
  land; Ask temper proposes none, and writes the words that chat would
  take. The client makes the move on the person's yes; no agent has a
  tool for it, and nothing is sent until the person sends it.
  - *The block:* in a turn's text or a chat's document, a fenced block at
    the top level, its info string `chat`, its lines the words, not empty
    and at most 4,096 bytes, split from the text as a `view` block is
    (`chat/conversation.md`, 3, *The block*); one indented, inside another
    block, empty or longer stays code. Any chat's text may hold one, drawn
    the same; Ask temper's instructions alone teach it
    (`../../domain/agent/ask-temper.md`, *Its instructions*).
  - *On the web:* its words as a quote, then the link "Start a chat with
    these words", which opens `NewChat` in the chat's project with them
    held and written into its composer, nothing sent, as How work runs'
    "Describe a way" holds its own (`settings-workflow.md`, 1, *Your
    own*). Where the project has no home repository as `NewChat` reads
    it, or none read yet, the words alone, with no link.
  - *In the terminal:* its words print quoted, in the conversation. On a
    chat's last committed agent text holding one, with no words of the
    person's after it and the chat not working, a list stands under the
    box as a reply's choices do (`../tui/pages/design-session.md`, 1, *A
    reply's choices*): "1. Start a chat with these words", the text's
    last block's, then "2. Tell it something else". Taking the first opens
    a new chat as `/new` does, its box holding the words, unsent; the
    second, Esc or typed words set it aside for that reply. A held
    question of the chat's, or a reply's choices, stands in its place,
    and with no home repository it stands not at all.

## 2. Open questions

- **Ask temper's opening after landing** (1, *Ask temper's page*): no
  journey prints the opening and the request's page is hand-made, so no
  render check compares it (`../web/look-requests.md`, 4). temper/ui reads
  the landed opening beside the request's page, on the forge's
  `docs/look/ask-opening`, at 1440, 1000 and 420 px: the two cards side by
  side and stacked, one hovered and both disabled, at night, a long
  project name, and the terminal's print; and tries each question on a
  real Ask temper chat. Owner: temper/ui. Default: each difference a
  finding filed back under the request's trailer.
- **Ask temper after landing** (`README.md`, `../view-navigation.md`, 1): try the small chat on ChatGPT and
  Claude Code through a proposal and an owner's Accept, then judge its
  instructions. The other views and sketches join at M3b of
  `../../draft/ask-temper.execution.md`. The page of preferences (`remembered.md`) is
  walked after landing, a line kept in one chat, read in the next and
  deleted there, and its gallery's prints read at a laptop's width and a
  phone's.
- **A fresh Ask temper chat from its composer** (1, *Ask temper's page*): a
  command ("/clear") once the composer takes commands. Default: "Start over" in
  its bar.
- **The reference's picture as a flow** (1, *temper's own way*;
  `../../draft/own-way.md`, 3): the reference shows no figures, the user's word of
  2026-11-06, and a flow is one path, its parts in parallel a caption until they
  branch. Default: the numbered list.
- **The table's QA row** (1, *temper's own way*): it says "Later"
  until QA after landing is built (`../../domain/findings.md`, section 8), then names
  its range as the other rows do. Default: "Later".

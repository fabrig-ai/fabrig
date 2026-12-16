# The view

## 1. Its shape

`temper-client-view` builds temper's pages as skein-ui's tree (skein's
`ui/README.md`), one owner, temper's:

- **Its state:** skein-ui's view (the last tree, a spare, node ids never
  reused); temper's phrasebook, English, with jig's words for jig's
  enums and a decision's facts (`jig-client`'s `words`) under it,
  overridden phrase by phrase where temper words them otherwise
  ("Funds 40 from your pool · 120 left, 80 after"), and
  temper's own phrase for what `jig-client`'s `words` does not say (an
  executor, an outcome); temper's bindings for the last tree; its
  limits; the instant its words next change (6).
- **The built-in English declarations** in `temper-client-view-words`'s
  `words.rs` are compiled once for each shell: the phrase numbers,
  literals and hole kinds are fixed. At start the shell gives the
  connector and text bounds to the phrasebook's construction; the
  phrasebook still checks the assembled language and its limits.
  The shell loads its words once: the checks of its limits read the
  words it loaded, and each view it builds owns a copy of them, cheap
  since a loaded phrasebook is a few blocks (skein's `ui/README.md`,
  section 9). Views share no words.
- **`build`:** at the shell's time, when the domain's shown count moved
  or that time has reached the instant its words next change (6),
  it builds the page in one outline (skein's `ui/README.md`, section 12), in
  the mockups' order:
  - *the rail (`view-navigation.md`, 1):* on a project page, every page but `Welcome`
    while a project is open and the link is neither signed out nor out
    of date, in place of the top bar below. In the browser the tab bar
    (`view-navigation.md`, 1) follows the main;
  - *the top bar,* on any other page, the frame wherever the rail
    isn't (the look request `outside-pages`; `web/look.md`,
    *Outside a project*): temper's mark, "temper", a link in the browser
    to where the root goes, `rail::root_home` (`web/addresses.md`, 1), and in
    the terminal to the inbox; then,
    signed in, at its right: "Offline" while the link is offline and
    "Behind" while a page's watch reopens, the person's name, "Sign out did not reach the engine." while that
    holds (`line.md`, 6), and "Sign out" once `me` is read or while that alert
    shows.
    Nothing else: no menu, no switcher, no navigation, no "Set up
    temper". Its link region holds the link's state's word in every
    state, as the rail's foot's does, so that the terminal's first line
    prints it (`line.md`, 4); the browser shows the region only while it says
    "Offline", so no "Signed out", "Connecting" or "Live" shows there.
    Until `me` is read, the top bar shows its mark alone, and the
    browser's night switch, so that no other frame shows before the first
    page. On `Welcome`, every step of
    it, the welcome's steps follow the mark once the deployment's read
    answers, and its right is the link region alone, before that read
    too: no person's name, no "Sign out" and no sign-out alert, and the
    browser draws the right only while it says "Offline" (the look request
    `welcome-top`, 2026-11-12). temper box's line is the Welcome step's,
    under its cards (`pages/welcome.md`, 1).
    In the browser the top bar's last child, after its right, is the
    rail's night switch (`view-navigation.md`, 1), on every page and in every state that draws
    the top bar, from its first frame, before `me` is read, since the
    look is the browser's, not the person's: on `Welcome` after the steps
    and the link region, elsewhere after the person's name and "Sign
    out", and after the mark alone while nothing else shows. The terminal
    draws none (the look request `night-switch-top`, 2026-11-18);
  - *while `me` is read,* the top bar alone, at every address but the
    sign-in page, the `Authorize` and approval places and the pages not
    about the work (below), which draw without `me`: no banner, an empty
    main marked busy and no tab bar, and the browser's terminal look waits
    too, so that no page's body shows before `me` says which project is open
    (the look request `outside-pages`);
  - *the accounts' banner,* while no account the person's work may use
    is usable (the `accounts` watch; jig's
    `client/domain/contract/watches.md`, 1.1), but in the playground's project
    while the playground runs or is leaving, whose work its scripted
    model runs (`forge/family.md`, 7): a region named "LLM account", its words and three buttons
    (`pages/accounts-words.md`, 1), on every page but the accounts page, `ConnectModel` and
    `Welcome`;
  - *the playground's panel and arrival guide:* on the web in the playground project's frame, with its own gutter or phone bar while the link is live (`pages/welcome.md`, 2; `forge/family.md`, 7). A held restart takes precedence over the empty-project main. Neither leaving nor restarting offers a guide.
    The rail's "Exit playground" remains the way out;
  - *the main:* the page at the address (`pages/README.md`), its title its level-1
    heading, but `Home`'s, whose headline changes with what it says:
    "Home". Under the top bar the main is *the column* (`web/look.md`
    , *Outside a project*): its level-1 heading, its words, then its
    acts, the first filled, the others outlined, a quiet link after
    them; a field and its act share a form. The sign-in page, the
    `Authorize` place, the approval page, the pages not about the work
    (below) and no project yet (`pages/welcome.md`, 1, *With no project yet*) are drawn
    in it; `Welcome`'s main is its own (`pages/welcome.md`, 1);
  - *at the approval place* (`pages/shared-behaviour.md`, 1, *The approval page*), in the browser
    alone: the top bar, as at the `Authorize` place, then the page's
    column as the main, whatever the link's state; no rail, tab bar,
    accounts' banner or playground guide, and no paragraph of the pages
    not about the work (below), whose words the column's own states
    take.

  Then skein-ui diffs it and keeps the tree.
- **The pages not about the work** (jig's `client/domain/pages.md`,
  section 8). While the link is signed out or out of date, `me` has
  ended (jig's `client/domain/client/watches.md`, 2). The top bar is then
  temper's mark alone, with the browser's night switch after it (1) and
  the terminal's link region (`line.md`, 4), no
  navigation is offered, and the main, in place of the page at the
  address, is the column: the link's state its level-1 heading,
  "Signed out" or "Out of date", and temper's words under it, one
  paragraph:
  - *signed out:* in the shell's words, which the view takes at
    construction: the browser's "To sign in, open a sign-in link temper
    printed." (`web/sign-in.md`, 1); the terminal's heading alone, which
    says it (`line.md`, 6);
  - *signed out, with a way of signing in:* in the browser alone, in
    place of the column above, the sign-in page's column: the heading
    "Sign in", and a link for each way the view was given at
    construction, "Continue with Google", filled, to
    `/sign-in/google?then=PATH`, `PATH` the page's printed address
    (`../protocol/sign-in.md`, section 7), then "Read public
    projects", quiet;
  - *signed out by Sign out, with a forge that signs in through
    temper:* the sign-in page, under its heading, for each such forge,
    "You signed out. FORGE keeps its own sign-in: sign out there too.",
    FORGE the forge's name (`forge/deployment.md`), read from the page's facts
    (`../protocol/openid-provider.md`, 3 and 6);
  - *signed out at the authorization:* the `Authorize` place's sign-in
    page, "to continue to FORGE" under its heading, its link's `then`
    the authorization's address (`../protocol/openid-provider.md`, 3);
  - *signed out at the approval:* the approval page's own column, "Sign
    in first" (`pages/shared-behaviour.md`, 1, *The approval page*), in place of the column above
    and of the sign-in page: with Google's way given, its "Continue with
    Google" returns to the approval with its code; without it, the
    printed link is the browser's way in;
  - *signed out, the link's sign-in not taken:* while the link's view
    says why its last sign-in installed nothing and the link stays
    usable (jig's `client/domain/client/sign-in.md`, section 1,
    `not_signed_in`), the paragraph says so in place of the shell's
    words: full, "All N sign-ins are in use; the earliest now expires
    MOMENT UTC unless it is used. This link stays usable until LINK UTC; after that, opening it
    has `temper-box serve` print a fresh one." (N the deployment's room,
    MOMENT the earliest saved expiry and LINK the link's own, each with
    its date beside its clock, "Oct 24, 09:30", as the accounts page says
    its moments, `pages/accounts-words.md`, 1: a sign-in's life is a day or more, so a bare clock
    would name tomorrow's as today's; the minute is the expiry's own, so
    the link serves a little past what it says); busy, "temper is busy. This
    link stays usable until it expires: open it again in a moment."; not
    ready, "temper is starting or stopping. This link stays usable until
    it expires: open it again in a moment.";
  - *signed out, the link spent:* while the link's view says why it can't
    sign in, the paragraph says so in place of the shell's words and of the
    sign-in page, in either shell, saying only what whoever holds the link already knows: used,
    "This link was already used. A fresh one is in your terminal."; past
    its expiry, "This link has expired. A fresh one is in your terminal.";
    any other, a real link of an older box or one that never was, "This
    link isn't from this temper. Use the one its terminal printed." The
    reason is the engine's: it remembers only its last 8 used or expired
    links in memory, so a forgotten link, after a restart included, reads
    as unknown (jig's `protocol/client/sign-in.md`). A page reached with
    no link keeps the shell's words;
  - *out of date,* the engine serving no version of jig's records that
    this client speaks, or having sent one this client can't read (jig's
    `client/domain/client/watches.md`, 2, `unreadable`): under "Out of
    date", in the shell's words, which the view takes at construction:
    the terminal's "Run the temper the engine runs."; the browser's
    "This page doesn't match temper's engine. Reload it to continue.",
    then the column's one act, "Reload", filled, which loads the page
    again at its address, and with it the engine's bundle
    (`web/serving.md`, 1). Both causes take the same words: a page from
    the engine's own bundle reads its engine's records, so either way the
    tab holds a page its engine has replaced. What is pending stays in
    the small store (jig's `client/domain/client/watches.md`, 2).

  Both are phrases of temper's phrasebook: `jig-client`'s `words` has
  none for the link's states, and temper arranges none of jig's
  pages (`README.md`, section 1). The page at the address is shown again once the link is
  starting, live or offline. When jig's records are served and the
  forge's are not, the link stays live, and the form says its own out
  of date (`forge/family.md`, 4).
- **`act`:** a shell's act on a node is resolved by skein-ui in the
  last tree to its binding, and decoded by temper's bindings into the
  domain's action. A node gone, or a token of an older tree, decodes to
  nothing (skein's `ui/README.md`, section 6).
- **Every node a person acts on has a role and a name,** since skein's
  fake person finds nodes only by them; nothing a person must know is
  said by style alone (skein's `ui/README.md`, section 8).
- **The look:** the mockups' (`web/mockups/style.css`),
  as style tokens each shell interprets or ignores; the terminal prints
  none, and the browser's stylesheet draws them (`web/look.md`).
  The composers are text areas that submit on Enter (skein-ui's
  `SubmitsOnEnter`), for the browser, and whose words may hold line
  breaks, counted within their bounds (4; `web/look.md`).

## 2. The forge's view

- **Words:** the forge's phrases in temper's phrasebook: the connector,
  resources, patterns and kinds (`forge/family.md`, 1); "Shown on the forge." (`forge/family.md`, 2);
  a change's panel's: its tag, its pull request's line, its steps,
  its step's lines, its holds, its gates' rows, its bounds and its
  panel's slot words (`pages/task.md`, 3); the form's title, field names, roles,
  rules and button (`forge/family.md`, 4), its title by the project's number included;
  the picker's nodes, "Not listed" and its refusals (`forge/family.md`, 4); the outcome
  (`forge/family.md`, 6); the form's out-of-date sentence (`forge/family.md`, 4); the forges' page's
  (`forge/deployment.md` and `forge/repositories.md`, 4); the navigation entries. Names (owners,
  repositories, branches, logins) are copied in, never translated.
- **The parts:** a connector, resource, pattern or kind is one text
  node of its words; a part the forge's side does not read is the
  paragraph of `forge/family.md`, 2; a part it reads is shown as `forge/README.md` says.
- **The form's page:** a level-1 heading (the title), then the form's
  nodes in the order of `forge/family.md`, 4: the forge's field, the picker's nodes,
  text fields with their values and write counts, the role as a choice
  group of three choices, home and ci as checks, the button, and after
  them a status for progress and an outcome, or an alert for a refusal.
- **The forges' page:** a level-1 heading, "Forges", then "Your
  forges" with their count and "+ Connect a forge", then a disclosure per
  listed forge, folded, named by the forge's name, its summary the
  forge's number, kind and `web` address, its connection and its line,
  holding its rows and its actions, "Remove" last, its confirmation in
  its place (`forge/deployment.md`); the playground's forge in a section of
  its own; a pasted value a secret field (`root.md`, 1.6), a
  link an external link (`line.md`, 5), and a connect's or an action's status
  under its button. While the `forges` watch is refused, the page says
  so in jig's words; until it has delivered, its headings alone.
- **`ConnectForge`:** its Settings path and level-1 heading, “Connect a
  forge”; the shared choice cards or the selected way’s panel, with its
  fields and acts. No Steps list or outer Choose card. A running or
  connected forge opens its row on Forges, where progress and installation
  acts live (`forge/deployment.md`).
- **The accounts page:** its level-1 heading, “Accounts”, its lede and
  account groups, each row a folded disclosure. Its summary names the
  account, holder, deciding source’s tag and line (`pages/accounts-words.md`, 1). Opening adds
  source order, source acts, rule, use facts and account acts, without
  repeating the summary’s name, models, Ready or Pays for. A secret field
  is the row’s (`root.md`, 1.6), and an act’s status stays under its row. Refused
  reads say why; undelivered reads draw only the headings.
- **`ConnectModel`:** its Settings path and level-1 heading, “Connect a
  model”; shared plan cards, then API key rows, or the selected way’s
  panel and acts. A sign-in’s address is an external link (`line.md`, 5). Success
  lands on Accounts with its confirmation and Start a chat, without a
  Ready page. The holder switch is one quiet link at the foot.
- **A flow's parts,** shared by `ConnectForge`, `ConnectModel` and the
  welcome, are the view's `flow` module. Choice cards, panels and controls
  use the shared connection tokens (`web/look.md`); progress is a list
  whose lines retain their state in words. Forges rows use the compact
  live list. The welcome alone keeps its frame’s Steps links (`pages/README.md`).
  Settings flows have no steps bar, outer Choose card or Ready card.
- **Bindings:** writing a field, choosing a role, toggling home or CI,
  choosing the picker’s forge or installation, checking repository rows,
  searching and nearing the list’s end, sending its plural adoption,
  making or copying, each forge action and navigation entry.
  Typed input is made here: the forge number's digits become a number,
  the checks' words a list, or nothing when they are not one, which the
  form marks invalid.
- **No drawings.**

## 4. Limits

The view's limits are skein-ui's (skein's `ui/README.md`, section 13), derived
from the domain's: each page's nodes at its conversation's bytes (`pages/chat/conversation.md`, 2)
and its other windows' most rows, the
forge's form and its outcome's lines, the kinds' list at its longest,
and one paragraph per part not read. Their text across a tree,
`text_bytes`, is the nodes outside a window's turns at a node's most
text, and each of a window's lines at what its reader may make of its
turn's bytes (skein's `ui/markdown.md`) and its disclosures' names:
a lower cap would be a guess, which skein-ui's builder turns into a
panic on the page past it. Their patches are four a node, the most a diff emits (skein's
`ui/README.md`, section 7). skein's text shell counts its worst-case print from these limits,
and reserves for each print only what that page's tree may print
(`line.md`, 8).

A note's body and a task's words are `long_text`, 131,072 on each of temper's
clients (the browser tier's bundle may name less, with its window: `web/testing.md`,
3), past a field's `text` (jig's `client/domain/client/README.md`, section 11), and
a chat's document's section is read within the view's `text_bytes`, which prices one.

A line of a conversation holds words the store took, and they are `long_text` too:
a person's message or reply, up to `people.words` (106,462 on `temper-box init`'s box,
its message bound, which it follows: jig's `protocol/limits.md`, 9, *A person's words*),
and an agent's message, question or answer and a result, up to
`tasks.message_bytes` and `tasks.result_bytes` (106,462 on it). Each draws whole in
the browser and the terminal, never cut (jig's `client/domain/client/README.md`, section
13). The window's bytes do not move: a line weighs what it holds within
`document_bytes`, including `LINE_ROOM` for each line and its parts, so a window
holds fewer lines the longer they are. The view prices the bytes at Markdown's
maximum nodes and text, plus ten structural nodes per `LINE_ROOM`, with room for
their names and text. A person's words waiting to be read total at
most `document_bytes` too (jig's `client/domain/client/conversations.md`), and the
view prices them so. A line past `long_text`, or a page of lines past
`document_bytes`, has its page refused and its read ended (`pages/chat/conversation.md`, 2): no box `temper-box
init` makes reaches one (`README.md`, section 5).

A composer, a chat's message, a new chat's first words, an agent's or a goal's
message or a question's reply, takes what a person types or pastes up to what one
message holds: `Me`'s `words_bytes`, the engine's `people.words`, within `long_text`
(jig's `client/domain/contract/documents.md`, 1). Past that nothing is cut, dropped or kept
stale: the words stay as typed, Send is disabled, Enter makes a new line, and a line
under the composer says how far over they are, counting the characters past the
bound: "That's 3,200 characters over what one message holds." The client holds an
edit's first `long_text` bytes and counts the characters past them in that line. A
browser's field keeps them, since a field's value is written only when its owner's
count moves (skein's `ui/tree.md`, 1.4), and a composer drawn anew shows what the
client holds. A suggestion's words and a choice's stay within `CUE_BYTES`, as a
cue's and a button's. The view prices one composer's value at `long_text`.

A chat's first message reads back whole. Past the engine's `documents.text_bytes`
(512 on `temper-box init`'s box) its spec comes marked cut, and the chat's page reads
the rest through `TaskText`, as a goal's page does (`pages/goal.md`, 2), drawing what it has, ending
in `…`, until it has it all or the read ended. The view prices that line at
`long_text`. It prices a question read whole (`pages/needs-you.md`, 1, *Whole*) the same, one to a page,
with at most 16 choices (`question::CHOICES`).

temper's client takes every document within the bounds the engine's
configuration gives its documents. A path's segments have a bound of
their own, 9, apart from the windows' rows (jig's
`client/domain/client/README.md`, section 11), at least the most the engine
admits in a name (`../protocol/configuration/limits.md`), so a page
of the forge's work is never refused for a path. A path longer than a
node's text shows its last segments after the mark `…` (as jig's
`client/domain/view.md`, section 7 cuts one), which adds nothing to the
view's limits. An authority's entries have a bound of their own, 16,
apart from the windows' rows (jig's `client/domain/client/README.md`, section
11), at least the most the engine admits in an authority's list
(`../protocol/configuration/limits.md`), so a task's page is never
refused for its authority, nor an amendment drafted from part of one.
Each of an authority's lists shows at most the rows per window, then
jig's mark (jig's `client/domain/view.md`, section 7), which adds
nothing to the view's limits.

Both presets receive the dark theme's turn and the CSV chat's turns whole:
three rows (`rows`, which bounds a turn's messages and a message's blocks
as well as a page's lines), 512 bytes of field text (`text`), and 131,072 bytes
of a turn (`long_text`): the turn being written (jig's thread's `live`), and a
committed turn's shared text (`turn_text`, which jig's transcript prices its
calls' names first: jig's `client/domain/client/README.md`, section 11). The CSV
chat's first turn fits with its
`delegate` input of about 1.2 KB, so its card appears at that call (5).
A conversation's window is bounded by what a view shows of one document,
1,048,576 bytes, not 16 lines (`pages/chat/conversation.md`, 2): the client
reads a document up to the wire's 16 MiB (`document_bytes`, `README.md`, 2),
and a view prices and draws at most that 1 MiB of one, cutting the rest.
jig's thread charges the bytes and `LINE_ROOM`, 64 bytes,
for each line, message, block, object and part. Its `lines` stays for jig's
reference UI and tools; temper sets it to the window's bytes over `LINE_ROOM`,
16,384, which the bytes reach first. The view prices its window from those
bytes, including Markdown and ten structural nodes per room. Earlier and
later reads let whole lines go at the opposite end, and read them again
when that edge nears the view; nothing says how many left. No second page
is read merely because the window has room: a chat's opening reads earlier
only until its history's end or a screen and a half held (`pages/chat/conversation.md`, 2, *Opening
history*), and from there the browser measures the log and the terminal
waits for `up`; the TUI's chat opens at its end and reads earlier pages
ahead of the person, a lead of three screens, within the window
(`tui/pages/chat.md`, 1, *Reading back*). An empty page with an older cursor
reads on in either shell. The engine's pages keep their own rows (its
`documents.rows`, at most the client's). Committed turns on both the chat
and agent task pages are priced by `turn_text`; cards and other fields
retain `text`.

A part whose watch's last delivery the client refused as too large (jig's
`client/domain/client/watches.md`, 1, `too_large`) draws, in its own place and in
place of what it would show from that watch, one line, "This couldn't be shown:
it's too large to read.", and its details, the part's subject, the field the
client refused and its bound: "Needs you: Charter.alternatives passes its bound of
16." The subject is the part's own name, its heading's words where it has one,
else its page's. The browser puts the details in a disclosure, "Details", under
the line; the terminal prints them as a second line under it. The rest of the
page draws as usual, the frame and the link's state among them: a part too large
says nothing of the link, and draws whatever its watch's state, opening, live or
behind, since what it holds is older than what the engine has. `me` is never
such a part: a `me` too large ends the stream (jig's
`client/domain/client/watches.md`, 2). The part heals by itself at its watch's
next delivery the client takes. The words are the phrasebook's, shared by both
shells, and the details' field and bound are the client's, never translated.

## 5. A delegation's card

A chat's delegation shows as the card of the task it made, at the call
that made it, or else at the result it sent back: a delegation as the
chips of the tasks it made, and their results (jig's
`client/domain/objects.md`, section 10), in one card per task, as
the mockups' first run shows it. For a change, it is the first form of
the change's chip in a chat (`forge/README.md`, 2.4 and 2.5).

- **Which tasks.** A `delegate` call that did not fail names the tasks
  it made: by the call's `objects`, each `Task(N)`, when jig's thread
  keys them there, and otherwise by its acknowledgement, temper's own
  words ("Delegated tasks: 2, 3", `temper-engine-smith`'s answers),
  which the domain reads N from (`README.md`, section 5). The chat's task document
  is not enough: it lists the chat's delegates while they live only.
- **Where it shows.** Once, at the first of its anchors the
  conversation's window holds: its call, or else a result block that
  carries its result, whose summary has a line "Result from task N:"
  after the inbox entry's "M: " (temper's inbox words,
  `temper-engine-domain`'s `inbox_words`); or else the chat's heard
  result from the task (its activity's `Heard`, a result from task N),
  which comes before the chat's resumed turn carries a result block and
  is never drawn as words of its own; or else, while the task
  lives, after the window's last line, as one of the chat's live
  delegates (its document's `delegates`). The chat's window holds a
  small conversation whole, its turns with their calls'
  acknowledgements (4), so the first run's change shows at the call
  that made it; in a longer conversation the call may leave the
  window, and the card shows at its result, or after the window while
  the task lives. Those words name a person's number as well as a task's: a
  result shows a card only once its task's document says this chat
  requested it (its `requester`), and keeps its work summary
  otherwise; such a number still takes one of the watches while the
  thread names it.
- **What it reads.** The chat page watches each such task's document
  (`Subject::Task`), as the task's own page does: its chip, its result
  contract, its hold and its result, which stay readable once it has
  ended. When the chat hears a delegate's result, it reads that task's
  document again once, so a cached running card takes its durable result
  without waiting for the chat's resumed turn or the watch's end.
  It watches those its thread's calls, results and heard results name, the
  newest first, then its live delegates, up to the domain's `reads`;
  one past them, or that neither names any longer, is unwatched, and
  leaving the page closes them all. A delegation whose document has
  not arrived, or past the bound, shows as its anchor's work summary,
  as any call does.
- **Its parts,** in the mockup's order, a region named "Task N":
  - a line with its number and kind, "TN · CHANGE", and its state; the
    kind is its result contract's: CHANGE, REPORT, VERDICT, APPROVAL;
  - its title, the chip's (jig's one title: its name where renamed, else
    the spec's first line), as a heading;
  - its result's words, once it has ended;
  - for a change, its steps, a list named "Steps": "Branch pushed",
    "Pull request opened", "CI passed", "Landed";
  - a link to its page, named "Task N" and reading "Task N ↗" (`pages/shared-behaviour.md`, 1, "Links are by
    number").
- **Its state,** in temper's words, from its document: "Running" while
  it lives, "Held" while held (why, on its page and in the inbox);
  once ended, "Landed" for a change done with a change's result,
  "Completed" for any other done (jig's word, as the task's page says
  it), "Failed", "Cancelled" (cancelled or withdrawn), and "Ended"
  otherwise.
- **Its result's words:** a landed change's, "CI passed. Landed ·
  merge commit ABCDEFG", ABCDEFG the first seven characters of the
  result's words' first line, which is the merge commit's id in hex (the
  engine's landing words, whose second line names the pull request,
  `../domain/root-translation.md`, section 1); any other result's words as they are; a failed
  task's reason.
- **The steps are a stand-in:** none ticked while the change lives, all
  four once it has landed, none otherwise. A ticked step is skein-ui's
  `completed` item, its tick the look's (STEP_DONE): a screen reader
  reads "Branch pushed completed" and the terminal prints "- Branch
  pushed (completed)" (skein's `ui/tree.md`, 1.2), so nothing is said by
  style alone (1). The change's live stages are later (`README.md`, section 5).
- **What it stands for:** the call's work summary, its result's, and
  the line that heard the task's result, whose words are the card's: a
  chat that shows a task's card shows none of them.
- **In the browser it is one line** (the greenfield mock's `.turn-tool`),
  the view and the terminal holding every part above:
  - *a delegated change:* the pen icon, "Change", its title in `--gf-ink-2`,
    its state in lower case, "held" in `--gf-signal` while held, its result's
    words once it has ended ("CI passed. Landed · merge commit 1a2b3c4"),
    then a link to its page, underlined as `.turn-tool button`. Its line of
    number and kind and its steps are hidden in the browser. The link's name
    stays "Task N"; its text is "Open" in the browser, "Task N ↗" in the
    terminal;
  - *a goal,* a delegate that is tracked, from its `goal` call or its
    document: the same line with "Started goal", its title in `.file` mono,
    its state and "Open".
- **The look:** the card's tokens (CARD and TASK_CARD, META, TITLE,
  DETAILS, a status's) and three of the steps: STEPS, STEP and
  STEP_DONE (`web/look.md`); on a chat's page these draw the line
  above, and elsewhere the mockup's `.steps`, `.step` and `.step.done`.
- **Where it is decided:** the domain's chat page holds each delegation
  (its task and its handle), and a pure function of the domain derives
  a card's facts from a task's document: its kind, state, title, words
  and steps ticked. The view lays them out with the phrasebook's words.
- **In the terminal** the TUI draws no card for a delegate
  (`tui/pages/chat.md`, 1, *a delegate's start and end*;
  `tui/pages/waiting.md`): a line where it started, at its call, a way's
  `start` among them (`delegation::started`), and a line where it ended,
  at its result or heard result, each drawn once; while it lives, a row
  above the box says what the chat waits on, and a list opened from the
  box says all of it, ended ones too. Nothing of a delegate follows the
  window's last line there, so the terminal departs from *Where it
  shows*'s last anchor and from *Its parts*. The page watches the tasks a
  `start` call names as it watches a delegate call's, for the terminal's
  lines; the browser draws no card at a `start` call, and its cards stay
  where this section places them.
- **The first run:** the chat is task 1 and the change it delegates
  task 2, so the person reads "T2 · CHANGE", Running, then Landed
  (`../draft/archive/first-run.md`, 2.1), and after the card the chat's next
  call, folded, "1 tool call", described "wait" (`pages/README.md`).

## 6. Times

- **The view's clock is the shell's.** The view builds at the wall
  time of the shell's iteration (`line.md`, 2; `web/shell.md`, 1) and says each
  time the domain's documents carry against it, both nanoseconds since
  the epoch. The same documents at the same time give the same words.
- **Six forms:** the mockups' five (`web/mockups/pages.js`, and the TUI's,
  `tui/whole-story/`), and a short span for a line with no room for two
  units. For a time T,
  E is the whole minutes from T to now, and 0 when T is ahead of now,
  as a machine's clock behind the engine's makes it:
  - *ago,* when something last happened: "just now" while E is 0;
    under 12 hours, E as a span with " ago" ("12 min ago", "1 h 28 min
    ago"); then by the calendar's day, "at HH:MM" on now's day,
    "yesterday" on the day before, the weekday ("Tue") within the six
    days before that, and earlier its date ("20 October"), with its
    year when not now's;
  - *span,* how long something has waited: "under 1 min" while E is
    0; "M min" under an hour; "H h M min" under a day, "H h" on the
    hour; then "N d", in whole days;
  - *short span,* a span in one unit, rounded down, where a line has no
    room for two: empty while E is 0; then as *span*, but "H h" under
    a day, in whole hours: "58 min", "1 h" for 1 h 58 min, "3 d". A
    line using it omits the span and its joining words when empty, or
    says "just now" when saying a move. An empty span still ticks at
    the first minute;
  - *clock,* when a moment of a conversation was: "HH:MM" on now's
    day, the weekday and "HH:MM" ("Tue 07:20") within the six days
    before it, and earlier its date and "HH:MM" ("20 October 07:20"),
    with its year when not now's;
  - *dated,* when a conversation was last active, said with its day:
    "today HH:MM" on now's day, else as *clock* ("Fri 18:40", "20
    October 07:20"), `TimeForm::Dated`;
  - *the day's rule,* a line before the first turn of each day a
    conversation's window holds, whose turns then say "HH:MM" alone:
    "Today · Thursday 22 October", "Yesterday · Wednesday 21 October",
    or the day's name and date ("Tuesday 20 October"), with its year
    when not now's.
- **The person's zone** sets the calendar's days and the hours the
  forms say: the browser's, in minutes east of universal time, an input
  of the shell's (`web/shell.md`, 1), read at start, so that a change of
  daylight saving shows at the next load. The terminal has none: universal
  time. *ago* and *span* are differences, and it moves neither. The words
  name no zone, as the mockups' don't.
- **The tick.** With each build, the view keeps the instant at which a
  word it drew next changes: the next whole minute of an ago under 12
  hours, of a span under a day or of a short span under an hour, a short
  span's next whole hour under a day, a longer span's next whole day, and
  the next midnight while it drew a word of the calendar's (a later
  ago, a clock, a dated, a day's rule). The shell wakes at that instant, and the
  view builds again although the domain's shown count has not moved
  (`line.md`, 2; `web/shell.md`, 1). A page that draws no time asks for no wake.
- **Where they are said:** a chats line's last activity or end, an ago
  (`pages/README.md`); a chat's turns and its end, clocks under the day's rules
  (`pages/README.md`); a card's wait, a span, in the inbox and on a chat's page; the
  ages and spans of a project's Home's tiles, short spans (`pages/home.md`,
  1.1, *Its tiles*); an
  update's arrival in the inbox, an ago (`pages/README.md`); the approval page's ask,
  an ago (`pages/shared-behaviour.md`, 1, *The approval page*); a remembered line's change, the
  day's rule's words (`pages/remembered.md`); on the TUI's launchpad a
  chat's or a goal's last activity, dated, and a need's wait, an ago
  (`tui/pages/launchpad.md`, 4 and 5). The task pages and the
  accounts page say their moments as their sections do (`pages/accounts-words.md`, 1, `pages/goal.md`, 2, `pages/task.md`, 2
  ), in universal time, and so does a full deployment's earliest end
  (1, the pages not about the work).
- **Fixed in the tests.** The view world, the terminal's goldens and
  the gallery build at a fixed time: the fixtures' `NOW`, and each of
  the gallery's worlds its own (`web/gallery.md`, 2). A test of a form
  steps that time to either side of the bound it reads (`testing.md`).

## 7. Open questions

- **A line past `long_text`** (4): `standard` with no override takes a message of
  262,144 bytes (`../protocol/configuration/settings-output.md`, 1), past `long_text`, and a page
  of its `documents.rows` lines can pass `document_bytes`. Its read ends and says so
  (`pages/chat/conversation.md`, 2), where a line would otherwise draw whole. Only a deployment with larger
  models reaches it. Default: so; or `long_text` and `document_bytes` grow with such
  a profile, or the engine stops a page at a client's bound.
- **A new chat's first words** (4): the engine takes a task's spec up to
  `tasks.spec_bytes`, 131,072, and its composer stops at `words_bytes`, 106,462 on a box, which
  jig's `client/domain/contract/documents.md`, 1 gives for a spec, a message and an answer
  alike. Default: one bound for every composer.
- **An edit past `long_text`** (4): the client keeps its prefix and a count of
  the characters beyond it; the browser keeps the whole value only while that
  field stays mounted and its value count stays unchanged. Keeping the whole
  edit across a new drawing, or in the terminal, needs room beyond that bound.
  Default: the bounded prefix and count, with Send disabled while any lies beyond.



- **A time's moment on demand:** an ago ("12 min ago") has no title
  or hover saying its moment. Default: none; the view can give the time
  node its moment as a hint (`skein/docs/design/ui/tree.md`, 1.2).

# Behaviour across pages

This document holds across pages, split from [`README.md`](README.md).

## 1. Across pages

- **Links are by number:** a chip, an entry or a line naming a task
  opens its page, from any page (jig's `client/domain/pages.md`,
  section 2).
- **A task's title on a line:** a task's title is jig's, its one name
  for a task: the name its requester gave it, else its words' first
  line, and a writer may leave it long (jig's
  `domain/tasks/README.md`, 3, *Its title*). A job's words are
  empty, so its title is its kind's, as Tasks names it (`tasks.md`, 2),
  on its page's heading and bar, a plan's rows and a held
  card's from line (`task-output.md`, 6). Wherever the client names a
  task, a chat or any other, it shows the title it reads, and no page,
  terminal screen or ctl command reads a name to show in its place
  (`chat/README.md`, 1, *A chat's name*). This applies to headings,
  links, lineage, tree lines, work references and cards, not to the
  words of the brief or conversation. Every line, row and card that
  names a task by its title cuts it past 80 characters,
  by one function of the views' shared parts, `shared::row_title`
  (`common::chat::row_title`, at `common::chat::ROW_TITLE`, 80): Work's
  goal row's cut (`work.md`, 1, *Its title*), at the last space that
  leaves it at most 80 with "…", or at a character's edge where there
  is none, its punctuation kept. It holds in the browser and the
  terminal alike, and in the TUI's lines from the same parts:
  - *Where:* Needs you's from line, its milestone and goal included,
    and its cards: a question, a proposal (its proposed tasks' headings
    and the question line a reasonless batch takes from them), a held
    task, a person task, an approval ("Approve TITLE on …"), funds, a
    group of findings' asking task (`needs-you.md`, 1); a card's SHORT
    and the need lines built from it; Home's lines, its cards, chats,
    milestones and Decided for you's rows (`home.md`, 1); the inbox's,
    the terminal's cards, their updates and the answered lines; a
    goal's task rows and its milestone's link (`goal.md`, 2); a task's
    plan rows (`goal.md`, 2, **A plan row's cells**) and its lineage
    bar (`task.md`, 2); Work's rows, cards and
    milestone groups (`work.md`, 1); the chats' rows and the chat
    switcher's list; a chat's goal bar, a delegation's card and line
    (`../view.md`, 5) and a proposal's line; the Changes rows; a close's
    delegate rows (`../root.md`, 1.6); a result's card; How it runs'
    budget rows; Tell's About line; the public pages' rows, whose
    "title cut" word follows only a title the cut left whole.
  - *A link's name* is the cut title too, as Work's goal row's is. The
    cut is drawn alone: the domain keeps the title whole.
  - *Whole:* a task's own page's heading, its taskbar's "TN · TITLE"
    and a change's or a person's header (`task.md`), and a goal's title
    in its page's header (`goal.md`, 2). A chat's heading keeps its own
    short form (`chat::short_title`, at 72), a wait's or a dependency's
    name its cut at 40 (`work.md`, 1, *A wait's names*), and the TUI's
    launchpad its cut to the row's room, after this one. The TUI's chat
    cards, a delegated task's and a proposal's, draw the title whole and
    let the screen wrap it (`../tui/pages/chat.md`, 1, *a card*): the
    shared lines keep the cut for the browser's terminal, and
    `shared::proposal_title` gives a proposal's whole.
- **Budgets off:** while `me` says the deployment's budgets are off
  (jig's `client/domain/contract/documents.md`, 1; jig's
  `domain/authority-budgets.md`, 2), no page shows what budgets say:
  no budget, spend, pool, what is left of one, fund act or hold's
  budget words. So Home's tiles leave out funds and a spent budget;
  Work's, a goal's, a milestone's and a task's rows and headers their
  "S of B spent" and "N spent"; a chat's and a talk's bars their
  spend; a proposal's and an acceptance's cards their budget and
  funds facts; Needs you no funds card or funds reason; Team its
  roles' and sessions' spend and the hand's budget field; How it runs
  its Budgets and its "money past a budget" line; the TUI's launchpad
  its money mark. A hold for its budget draws as a hold, without its
  budget words. The layout closes over what it leaves out: a line, a
  cell, a column or a section left empty is not drawn, nor the
  separator beside it, and a form's budget field left out sends what it
  sends untouched. It holds in the browser, the terminal and the TUI,
  and moves live with `me`. With no `me`, before it comes or for a
  public page's reader who is not signed in, none shows, since such a
  reader has no `me` to say. On, each page is as its document says. No page names a help page about budgets,
  on or off.
- **A task's words after its title:** a card or page that draws a
  task's title and then its words leaves the words out when they are
  only the title it draws: whole, not cut, their first line that title,
  with nothing past their first line feed but spaces, tabs, carriage
  returns and line feeds. Words whose first line isn't the title, a
  renamed task's, are drawn whole, so a renamed chat's full task page
  keeps its brief even if it is only a first line. The page compares
  the words with the title it reads, never a name. One function
  of the shared parts says it, `shared::only_title`, given the words
  and the title (`common::chat::only_title`). It holds on the terminal's inbox
  cards, the goal's page's needs bands, which draw
  those cards, and an agent's task's "Task brief" (`task.md`, 2).
  Needs you's held task, funds and person task cards, whose from line
  names the title, draw only the words past their first line, by a
  function beside it (`needs-you.md`, 1, *Its title once*). A
  title the card cuts is then read whole on its task's own page, whose
  heading keeps it. A proposal's card differs, since its tasks have no
  page yet: each proposed task's heading is its title, cut, and the
  words under it are those past the first line, or, where the heading
  is cut, its words whole, so that its whole first line is on the card
  once. A person task in words reads as a question and draws no title
  heading over its words (`needs-you.md`, 1). A goal's page draws no
  words of its goal (`goal.md`, 2, **Not drawn**), and a chat's request
  is its conversation's first message, kept.
- **The approval page** (`../../draft/tui.md`, 4.2;
  `../../draft/tui-remote.md`, 5.3; jig's
  `protocol/client/sign-in.md`, *A sign-in approved by a browser*):
  where a person signed in to the browser approves a terminal's sign-in,
  in the browser alone. Its terminal's side is 7.1.
  - *A place of its own,* `Place::Approve { code }`, at `/terminal`
    (`../web/addresses.md`, 1), beside `Authorize`: no page's address, so the
    pages and the forge's side are left as at any place that isn't
    theirs (`../root.md`, 1.3), and the frame is the top bar alone (`../view.md`, 1). `code` is an
    `ApprovalCode` (jig's wire), or none. Its state is the root's, in a
    module of its own, `approve`, beside `authorize`: made when the place
    is gone to, dropped when it is left, and kept nowhere, the small
    store included. `Domain::approval()` gives it to the view, and the
    root's shown count moves with it.
  - *Opening it approves nothing.* With a code, the page reads the
    approval, `jig-client`'s `ReadApproval { code }`, once the link is
    live and an exchange is free, as the `Authorize` place sends its
    own; until then, and while it is read, it says "Reading CODE…".
  - *The ask's kind decides the press,* as the read answers it (jig's
    `protocol/client/sign-in.md`, *Its kind*), never the page's origin:
    a `returned` ask, with a loopback return, is approved by one press,
    its code read from the address; a `typed` ask, made by the public
    name with none, only by its code typed into the field, on every
    origin, the listener's own address through a tunnel among them; a
    `listener` ask, made by the listener's own address, as on one
    machine, its code read from the address. The page keeps whether its
    code came from the address or was typed: a code from the address
    whose read answers `typed` is dropped, the address replaced with
    `/terminal` as a code that doesn't read is (`../web/addresses.md`,
    1), and the field shown, empty, with no alert; a typed code whose
    read answers `typed` is the ask, waiting.
  - *With no code,* or one the address carried that doesn't read
    (`../web/addresses.md`, 1), it asks for one: a field named "Code" and
    "Check". The field keeps what is typed up to jig's bound on a typed
    code (`CODE_TYPED_BYTES`, 32 bytes), and marks a field typed past
    it; "Check", or Enter, reads it as the address's code is read,
    `ApprovalCode::parse`: letters of the code's alphabet in either
    case, hyphens and spaces ignored. One that reads is read as above;
    one that doesn't, or a field typed past the bound, stays in the
    field with the alert below. A typed code changes no address. The page never
    lists the approvals that wait: the engine reads one by its code
    alone.
  - *Its states,* each in the column (`../view.md`, 1; `../web/look.md`, *Outside
    a project*), its level-1 heading, its words, then its acts, the
    first filled and the others outlined, CODE the code as shown
    (`WDJB-MJHT`), large, in mono, on the surface; "Check" filled beside
    the field, the field named "Code" above them; while deciding,
    "Approving…" or "Refusing…" stands in the acts' place:

    | State | Heading | The column | Its acts |
    |---|---|---|---|
    | asking for a code | "Sign in a terminal?" | "Type the code your terminal shows.", the field | "Check" |
    | a typed code that doesn't read | "Sign in a terminal?" | the same, the field as typed, and the alert "That isn't a terminal's code. Type the eight letters your terminal shows." | "Check" |
    | reading | "Sign in a terminal?" | "Reading CODE…" | none |
    | the ask, waiting, by the listener's address (`listener`) | "Sign in a terminal?" | CODE, large; "Asked AGO from ADDRESS" (below); "Approve only a code your own terminal shows." | "Approve", "Refuse" |
    | the ask, waiting, with a loopback return (`returned`) | "Sign in a terminal on this computer?" | CODE, large; "Asked AGO from ADDRESS" | "Approve", "Refuse" |
    | the ask, waiting, its code typed (`typed`) | "Sign in a terminal?" | CODE, large; "Asked AGO from ADDRESS"; "Approve only a code your own terminal shows."; and, where the ask's source and the reading browser's are both known and differ, "It was asked from another network than this browser's." | "Approve", "Refuse" |
    | deciding | "Sign in a terminal?" | the ask's, "Approving…" or "Refusing…" in its buttons' place | none |
    | approved, handing the sign-in to the terminal (a loopback return's grant answered) | "Approved" | CODE; "Handing the sign-in to your terminal…" | none |
    | approved, waiting for the terminal's take | "Approved" | CODE; "Waiting for your terminal to sign in…" | none |
    | signed in, taken | "Terminal signed in" | "Signed in. You can close this tab." | none |
    | refused | "Sign-in refused" | "This terminal's sign-in was refused. Nothing was signed in." | none |
    | expired | "Code expired" | "This code has expired. Ask again in your terminal." | none |
    | used | "Code already used" | "This code was already approved or refused. If your terminal isn't signed in, ask again there." | none |
    | unknown | "Unknown code" | "temper doesn't know this code. Check the code your terminal shows, or ask again there." | "Type a code" |
    | signed out | "Sign in first" | "This browser isn't signed in to temper. Open the sign-in link temper printed first, then open this page's address again: your terminal shows it." | none |
    | signed out, Google's way given (the view's `Ways`, `google` and an origin) | "Sign in first" | "This browser isn't signed in to temper. Sign in, and this page comes back with your terminal's code." | "Continue with Google", to `ORIGIN/sign-in/google?then=PATH`, PATH the approval's printed address with its code, `/terminal?code=CODE` (`/terminal` with none), percent-encoded as the sign-in page's (`../../protocol/sign-in.md`, section 7) |
    | busy, not ready or lost | "temper couldn't answer just now" | "It is starting or stopping, busy, or out of reach. Try again in a moment." | "Try again" |

  - *Where the ask came from:* AGO is `../view.md`, 6's *ago*, from the
    read's wall time; ADDRESS the ask's source, an IPv4 address in
    dotted decimal and an IPv6 one in RFC 5952's text, as core's
    `IpAddr` prints them, "Asked just now from 203.0.113.7" under a
    minute, "Asked 3 min ago from 2001:db8::7" after; with
    none, "from an unknown address". The read's own source, the reading
    browser's, is said nowhere but in the `typed` row's comparison.
  - *Deciding:* "Approve" and "Refuse" each send `DecideApproval {
    code, approve }` once, when the link is live and an exchange is
    free, and the page is deciding until it is answered: approved,
    refused, used, expired or unknown as the table says. Nothing sends
    a decision by itself, and none is sent again.
  - *The hand-off,* for an approval answered `Approved { loopback }`
    with a loopback return (jig's `protocol/client/sign-in.md`,
    *Approved with a loopback return*): the page is handing, and
    replaces its address with
    `http://127.0.0.1:PORT/approved?grant=GRANT`, the root's `Request::Leave {
    to, replace: true }`, which the browser's shell carries out, so that no history entry holds it: PORT the
    port of that answer, never one from the page's address, the host
    always `127.0.0.1`, never one the ask or the address named, the
    path always `/approved`, GRANT the grant's 32 bytes in base64url
    with no padding (RFC 4648, 5), 43 characters. The grant is held
    for that address alone: never shown, kept, logged or put in the
    small store. The terminal's listener there takes the sign-in and
    sends the browser back to `/terminal?code=CODE`, which reads it
    taken: "Terminal signed in" (`../../draft/tui-remote.md`, 5.1). Until
    the page is left it reads again each second, as approved. A
    browser that never reaches the terminal leaves the approval
    approved and untaken, and it ends expired, signing nobody in. An
    answer approved with no loopback return is approved, as before.
  - *Approved:* the page reads the approval again each second
    (`approve::AGAIN`) while it stays approved, from the answer's
    turn, to learn the terminal's take: taken is signed in, and the
    reading ends. The approval's own expiry ends it otherwise, answered
    expired (jig's `protocol/client/sign-in.md`, *Never taken,
    nothing made*), so a page left open reads at most for the
    approval's ten minutes. A read answered busy, not ready or lost
    meanwhile keeps the page approved and reads again a second later.
  - *Ended:* signed in, refused, expired, used and unknown read no more.
    "Type a code" returns to the field, empty, its code dropped.
  - *Signed out:* the link signed out, before a read or after, or a read
    or a decision answered signed out (which signs the client out,
    jig's `client/domain/client/sign-in.md`, section 1), draws "Sign in first"
    in place of the pages' signed-out paragraph and sign-in page (`../view.md`, 1).
    An answer of not a browser draws it too: the page's exchanges carry
    the cookie (`../web/sign-in.md`, 1), so the answer says they reached the
    engine without it, and the remedy is the same. The printed link's
    sign-in lands on `/welcome` (`../web/sign-in.md`, 1), so the person comes
    back by the address their terminal shows; a Google deployment prints
    no link, and its "Continue with Google" returns to the approval with
    its code, so a person signing a terminal in there is never stuck
    (the look request `outside-pages`). Its `then` keeps the address's
    code whatever the ask: signed out, the page can't read the ask's
    kind, and a `typed` ask's code is dropped by the read after the
    sign-in, as above. The page's codes, acts and
    `then` are the TUI's too (`../sign-in.md`, 1.1): only its states' look and words are
    the browser's.
  - *Busy:* a read or a decision answered busy, not ready or lost.
    "Try again" reads the approval again, from its code, so that a
    decision lost on its way back shows as it stands.

## 2. Open questions

- **The greenfield mock's Away** (`home.html`, `phone.html` and
  `settings.html`'s `#away`): the mock draws a switch in the rail's foot,
  a chip in the phone's top bar and a spell on Home, which the dial
  replaced (`../../draft/autonomy-dial.md`, 6): no page draws them, and
  the dial is Settings' alone (`settings-workflow.md`, 1, *Its rows*).
  Default: the mock's Away is not drawn.

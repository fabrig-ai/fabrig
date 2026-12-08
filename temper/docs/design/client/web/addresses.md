# The browser's addresses

The browser's addresses and navigation are split from [the browser overview](README.md).

## 1. Addresses

- **Each page's address is a path,** by temper's address codec, a
  module of `temper-client-domain`, step code, total and bounded:

  | Page | Path |
  |---|---|
  | `Inbox { filter }` | `/<project>/needs` for a project, `/needs` across projects, with the filter's query |
  | Open need | `/<project>/needs/<key>` for a project, `/needs/<key>` across projects, with the list's filter and card selector below |
  | Decided for you detail | `/<project>/needs/decided/<number>` for a project, `/needs/decided/<number>` across projects, with the list's filter and decision identity below |
  | `Home { project }` | `/<project>` |
  | `AllHome` | `/home` (`../pages/README.md`, *Home on All projects*) |
  | `Work { project }` | `/<project>/work` (`../pages/work.md`, 1) |
  | `Changes { project }` | `/<project>/changes` |
  | `Waits { project, filter }` | `/<project>/waits`, and its filter's query (`../pages/waits.md`, 1) |
  | `Tasks` | `/<project>/tasks` and `/<project>/tasks/<task>`, with the list's picks in the query and bare `raw` for the detail's Raw transcript (`../pages/tasks.md`, 1) |
  | `Settings { project }` | `/<project>/settings` |
  | `Repositories { project }` | `/<project>/settings/repositories` |
  | `Models { project }` | `/<project>/settings/models` |
  | `Builders { project }` | `/<project>/settings/builders` |
  | `Role { project, charter }` | `/<project>/settings/roles/<charter>` |
  | `Rule { project, kind, number }` | `/<project>/settings/rules/<kind>/<number>` |
  | `Ask { project }` | `/<project>/ask` |
  | `Goals { project, filter }` | `/<project>/goals`, and its filter's query |
  | `Team { project, role }` | `/<project>/team`, and `?role=N` for `Some(N)` |
  | `Chats { filter }` | `/chats`, and its filter's query |
  | `NewChat` | `/chats/new`; a query, `?draft=1` among them, dropped |
  | `Accounts` | `/accounts` |
  | `Members` | `/deployment/members` |
  | `Limits` | `/deployment/limits` |
  | `Chat { task }` | `/chats/<task>` |
  | Standalone handed HTML reader | `/chats/<task>/files/<number>/preview` (`handed-preview.md`, 1) |
  | `Task { task }` | `/tasks/<task>` |
  | `Work { task }` | `/work/<task>` (`../pages/piece.md`, 1) |
  | `Adopt { project }` | `/<project>/adopt` |
  | `Welcome { step }` | `/welcome`, and its step's query |
  | `Forges` | `/forges` |
  | `ConnectForge { forge }` | `/forges/connect`, and its choice's query |
  | `ConnectModel { way }` | `/accounts/connect`, and its way's query |
  | `Authorize { query }` | `/oauth/authorize`, and the query as the address carried it, within jig's bound on an authorization's query (`../../protocol/openid-provider.md`, 3) |
  | `Approve { code }` | `/terminal`, and `?code=` the code as shown, `WDJB-MJHT` (`../pages/README.md`, *The approval page*) |

  `<task>` is the task's number in decimal and `<project>` the
  project's name, as `me` spells it (below). A later page's path comes
  with it, in this shape (`/<project>/board`); a later page at a new
  first segment adds its word to temper's reserved names (below). The
  public pages' paths, under `/public`, are `public.md`'s.
- **A preview's address** names the chat and its handed-file number, never a name, worker, credential or grant. Print both as decimal; read the codec's bounded ASCII decimal with no leading zeroes except `0`, rejecting overflow. The page listener and reader startup use one shared protocol helper for these segments, ignoring the query and accepting a single trailing slash as the codec does. The client exposes it through its address module; the listener does not depend on the client's domain or view. A valid address selects a reader, not evidence that the file exists.
- **A project's address is its name** (`../../draft/project-addresses.md`,
  5): every page of a project is under its name, `/fabrig`,
  `/fabrig/changes`, `/fabrig/tasks/12`, `/fabrig/needs`, never its number.
  - *Read:* the codec reads a first segment no fixed page holds as a
    name when it is in jig's shape of a project's name (jig's
    `domain/model.md`, 6.1), its tail read as a project's page's, and
    gives `Place::Named`, the name and the tail; a segment out of that
    shape, or a tail no project's page has, is a path that is no page.
    The codec reads nothing else: `Place::Named` is resolved by the
    client once `me` is read, as the root is, the main empty and busy
    until then (`../view.md`, 1). The name is looked up among `me`'s
    projects as jig compares names, ASCII's case, the names being
    ASCII: found, the page opens at that project's number and the
    address is replaced with the printed one where it differs,
    `/Fabrig/changes` with `/fabrig/changes`; not found, a project the person
    is not in or a name a rename left behind, it is a path that is no
    page (the user, 2026-12-05).
  - *Printed:* the codec prints a project's page from the address and
    `me`, at the name `me` holds for its number. A project `me` doesn't
    list has no named page shown (`../pages/home.md`, 1.1). The browser's
    address, the links' hrefs and the terminal client's link to the
    browser (`../tui/box-web.md`) all print from the `me` the pages draw
    from; only the inbox's old numeric links below may still show a
    number before it can be resolved.
  - *Renamed:* `me` bringing a project's new name replaces the open
    page's address with the new one, and the links' hrefs print it.
  - *Not a project's:* jig refuses as a project's name each word temper
    gives it as reserved (jig's `domain/model.md`, 6.1), the first
    segments of temper's own addresses, so that `/home` is always All
    projects' Home: the client's `needs`, `home`, `chats`, `tasks`, `work`,
    `accounts`, `forges`, `deployment`, `welcome`, `terminal`, `told`,
    `remembered`, `oauth` and `public`, and the server's routes `jig`,
    `bundle`, `robots.txt`, `sw.js`, `manifest.webmanifest` and
    `sign-in` (`serving.md`, 1).
- **The root, `/`, opens Home,** never Needs you, whatever waits (the
  user's ask of 2026-11-18). It is no page's address: the codec reads `/`
  whose query sets no field of the inbox's filter (below) as
  `Place::Root`, and the client opens, once `me` is read, the page
  `temper_client_domain::pages::rail::root_home(me: Option<&Me>) ->
  Address` names: `Home { project }` for a person in exactly one
  project, `AllHome` for one in two or more or in none, and for no `me`.
  The address is then replaced with that page's; until then it stays `/`,
  and the main is empty and busy, as at every address while `me` is read
  (`../view.md`, 1). `/` whose query sets a field is an inbox link from
  before Needs you had its own address: it opens Needs you with that
  filter, its address replaced with the printed one,
  `/?kind=question&goal=9` with `/needs?kind=question&goal=9`. The
  terminal opens at the inbox as before (`../line.md`, 10).
- **The inbox's path selects its project;** `kind` and `goal` stay in
  the query, in that order. `/needs` is the inbox across projects and
  `/fabrig/needs?kind=question&goal=9` filters fabrig's inbox by kind and
  goal. A goal is a decimal number. A kind is `proposal`, `question`,
  `held` or `person-task`: the kind's button word (`../pages/README.md`'s
  inbox), in lower case, its space a hyphen. The codec reads fields
  between `&`, each `name=value`, dropping an unknown field, an invalid
  value (`kind=reply`, `goal=07`, a number past its type) or a name after
  its first valid value. A named path's project cannot be overridden by
  the query.
  - *Old links and notifications:* a `project=N` query on `/needs`, on
    a detail below it, or on `/` still selects project N. Once `me`
    names it, replace that history entry with the named address,
    preserving the kind, goal and detail. Without a known name, keep
    the numeric address and its scope, never broadening to All projects.
    Sign-in keeps the inbox's return path at either spelling
    (`sign-in.md`, 1).
  The inbox's query, the chats list's (below), the open task and
  transcript mode on Tasks, the welcome's step,
  `ConnectForge`'s choice, `ConnectModel`'s way (below),
  `Approve`'s code (below) and
  `Authorize`'s query, kept as it came and never printed again, alone
  are in an address, and another page's query is dropped, `/chats/7?x=1`
  replaced with `/chats/7`.
- **A need's address names its open card,** not its position in the list
  (`../pages/needs-you-state.md`, 1, *At*). Append the key to the list's
  path and keep its query. A task key is `<task>` with `at=question-N`,
  `at=words-N`, `at=proposal-N`, `at=held` or `at=person-task` after the
  list's filter, as in `/fabrig/needs/12?kind=question&at=question-8`.
  A question, message and proposal use their own number N: a task can
  have several needs at once. A task key without `at` opens only an
  unambiguous live need of that task. Other keys are `approval/<change>`,
  `proposal/<party>/<number>` and `follow/<project-number>/<follow>/<after>`,
  where `after` is the queue entry's 64 lowercase hex digits. These keep the
  existing decimal identities. An explicit key that doesn't name an open
  card never falls through to another card. Saved `finding/<project-number>/<number>`
  paths return to the list with its project and goal filter; `kind=finding`
  is dropped like any unknown kind.
- **A decision's number is local to its project.** The project in
  `/<project>/needs/decided/<number>` (or in a legacy `project` query)
  identifies the decision's project. A link from a list across projects
  prints `in=<project-number>` after the filter; `in` identifies the
  decision without filtering the list on return. An `in` that matches
  a project already selected by the list is redundant and not printed;
  one that conflicts makes the explicit key malformed. Without a project
  from either source, the number opens only an unambiguous match; never
  choose the first of several projects or infer uniqueness from a partial
  read. The usual decimal and filter rules apply. A malformed detail
  path or explicit key
  is no page; an absent or ambiguous card, once known, returns to the
  filtered list by replacement.
- **Links opening Dashboard** can carry `/<project>?view=dashboard` so
  an opened or copied link reaches the intended mode. The hint opens
  Home on Dashboard for that entry (`../pages/home.md`, 1.1, *Its mode*)
  and replaces the path with bare `/<project>`. Reloading the bare path
  follows Home's ordinary mode rule. `/<project>/work` opens Work, not
  Dashboard.
- **The chats list's filter is its query,**
  as the inbox's (the user's pick, 10-23): none for "All", so that
  `/chats` is the list whole; `?state=live` for "Live"
  and `?state=closed` for "Closed", `?state=drafts` among those dropped. A `state` that
  doesn't read as one of the page's, or a field of another name, is dropped,
  and the address replaced with the printed one. `/tasks/9?state=live` reads as
  `/tasks/9`. A filter chosen is a move (below).
- **The goals' filter is its query,** as the chats list's: `/<project>/goals`
  is the list whole; `?state=needs` for "Needs you", `?state=live` for
  "Under way" and `?state=ended` for "Ended"; any other value reads as the
  list whole and prints without it. Choosing one is a move.
- **The welcome's step is its query:** none for its first step,
  Welcome, so that `/welcome` is the welcome and decides by the store's
  state; `?at=welcome` for that step asked by its link, which stays on it
  unless the state is whole; `?at=forge`, `?at=model`
  and `?at=ready` for the others (`../pages/README.md`, The welcome). As
  the inbox's filter, an `at` that doesn't read as a step, or a field
  of another name, is dropped, and the address replaced with the
  printed one: `/welcome?at=done` opens the welcome at `/welcome`.
  Its Forge step adds its choice, as `ConnectForge`'s (below):
  `/welcome?at=forge&forge=3`; its Model step its way, as
  `ConnectModel`'s: `/welcome?at=model&provider=1&way=key`.
- **`ConnectForge`'s choice is its query:** none at Choose, so that
  `/forges/connect` is the flow's first step; `?forge=github`,
  `?forge=owned` or `?forge=managed`, a kind to make, GitHub, Forgejo
  on this machine or Your Forgejo; or `?forge=N`, N a kept forge's
  number in decimal (`../forge/deployment.md`). A value that doesn't read as
  one, or a field of another name, is dropped, and the address
  replaced with the printed one. It reads a number, not the
  deployment's forges: a number that names no forge shows Choose.
- **`ConnectModel`'s way is its query:** none at Choose, so that
  `/accounts/connect` is the flow's first step; `?provider=N&way=W`,
  N an LLM provider's number in decimal and W `sign-in`, `program` or
  `key`, in that order, for the way of that kind its provider offers
  (`../pages/README.md`, `ConnectModel`). The two go together: one without
  the other, a value that doesn't read as its field's, or a field of
  another name, is dropped, and the address replaced with the printed
  one. It reads a number and a kind, not the configured providers: a
  way they do not offer shows Choose. A sign-in's way may add its
  sign-in's source, `&source=S`, S a source's number in decimal, once the
  sign-in is answered, its history entry replaced (`../pages/README.md`,
  `ConnectModel`, A reload while it waits):
  `/accounts/connect?provider=1&way=sign-in&source=7`. A source on
  another way, or one that doesn't read as a number, is dropped as
  above.
- **The approval page's code is its query:** `/terminal` is the page
  asking for a code, and `?code=WDJB-MJHT` carries one, the code as
  shown, four letters, a hyphen and four (`../pages/README.md`, *The
  approval page*). The codec reads the first `code` field whose value
  reads by jig's `ApprovalCode::parse`: eight letters of the code's
  alphabet in either case, hyphens and spaces ignored, within 32 bytes,
  with no percent-decoding; it drops one that doesn't read, one named
  again after it and a field of another name, and the address is
  replaced with the printed one: `/terminal?code=wdjb-mjht` with
  `/terminal?code=WDJB-MJHT`, `/terminal?code=AEIO` and
  `/terminal?x=1` with `/terminal`; so is a code whose read answers a
  `typed` ask, which only a typed code approves. Its printing,
  `address::print_approve(code: Option<ApprovalCode>)`, `/terminal`
  for none, is the shown form, upper case, and the only one: the TUI makes its tab's address from the engine's
  address and this path alone (`../sign-in.md`, 1.1). The place is no
  page's address, as `Authorize` is none: the pages' links never lead
  to it, and the person reaches it by the address alone. The code is
  no secret (jig's `protocol/client/sign-in.md`, *Its risk*), and
  the server's `Referrer-Policy: no-referrer` (`serving.md`, 1) keeps it from any
  other site the page might link to. temper's server answers `GET
  /terminal` with the page, as it answers every path that is no route
  of its own (`serving.md`, 1).
- **A filter chosen is a move** (below), with its history entry: a
  link's, at the page's top with the focus on its heading, and back
  returns to the filter before. Like any move it folds the open
  disclosures (`look.md`). Needs you has no filter menus; its filters remain
  address fields (`../pages/README.md`). A move
  that stays on the chats list, between `Chats` and `NewChat`, or on one
  goal's page, changing its filter alone, keeps the page: its composers' words, the
  closed chats and ended delegates it read, which it reads not again;
  the inbox's filter, a query the engine answers, reads its page anew.
- **A path that is no page** opens Home as the root does, and the
  address is replaced with that Home's (draft-2's answer of 2026-11-18:
  a broken path lands where the root does). `/projects/<n>/…`, a
  project's address before its name was, is one: nothing reads it (the
  user, 2026-12-05). The codec never prints a path under `/jig`,
  `/bundle/`, `/test/` or `/forges/N/github/`, temper's routes for
  GitHub's steps (`../forge/served.md`, 1), nor `/robots.txt`.
- **Moving** is skein's (skein's `ui/web/README.md`, section 7): a link pressed
  is a move within the client, with a new history entry; back and
  forward are moves too, each entry keeping its scroll; a reload, or an
  address typed or opened, is a new client at that address (jig's
  `protocol/browser/README.md`, section 10). Back or forward to an entry
  of a client left by such a load is a new client at its address, or,
  where the browser kept that client, its return (skein's
  `ui/web/README.md`, 7): the client leaves
  the page it showed and comes back to it, so what goes when the person
  leaves a page has gone, as Accounts' completion line
  (`../pages/accounts.md`, 1, and `../pages/accounts-words.md`, 1). That a client opens at the inbox
  (`../root.md`, 1.4) is the terminal's: in a browser the address is the
  browser's, and the client keeps no record of its own.
- **Tasks:** changing picks keeps the list's viewport. A task's
  own page is a new history entry, not an in-place selection. Back and
  Forward restore each entry's page scroll, and the transcript box's own
  scroll for a detail entry. A new task page with a transcript opens the
  box at its end (`../pages/tasks.md`, 3). Changing its transcript mode
  replaces the entry and keeps its viewport and reads; a canonical
  replacement during a history traversal still restores the destination
  entry's scroll.
- **Needs you:** opening from a list pushes the detail entry. Back and
  Forward restore each entry's scroll. Steps between needs and the move
  after holding an answer replace the current entry, as does a detail
  whose card has gone. List and detail keep the same reads at the same
  filter; reload resolves the key against the new client's reads.
- **A heading drawn after its page** (the answer of 2026-11-06 to the
  `ui-composer-focus` task `composer-focus`): a new entry whose level-1 heading
  isn't drawn yet, as a chat's isn't until its task is read, has the focus on the
  main (skein's `ui/web/patches.md`, 1). When the heading is drawn, the shell moves the focus from the
  main to it, unless the focus has moved meanwhile: a focus placed since keeps its
  place, even back on the main, and a focus request ends the wait. While
  `me` is read the main is empty and marked busy (`../view.md`, 1), so a
  new entry then has the focus on it, and the page's heading drawn once
  `me` is read takes it alike, the page's main being that node (skein's
  `ui/README.md`, 7). A new entry with no main yet waits for its
  main alike: when the main is drawn, its heading takes the focus, or the
  main until the heading comes, unless the focus has moved or a focus
  request came meanwhile.

- **Internal links** resolve through the completed view's bindings. The
  signed-in shell supplies the view's revision to the page part: no patches
  and the same revision leave its links alone. A new revision can change
  their paths even when their visible nodes did not change.

## 2. Open questions

- **The terminal approval page after landing** (`addresses.md`, 1, and `sign-in.md`, 1 and `look.md` and `gallery.md`, 2):
  check `/terminal` in a signed-in browser on a fresh box, its typed-code
  entry and the twelve `approve-*` gallery states at narrow and wide
  widths. Domain, view and shell tables and gallery prints establish no
  rendered browser result. The TUI's own flow and walk follow
  `../../draft/tui.execution.md`, M2.
- **A heading drawn after its page, in skein's reference** (`addresses.md`, 1): the kit's rule
  stops at the main (skein's `ui/web/patches.md`, 1), and any application whose page reads
  before it draws its heading meets what this shell repairs. Default: this shell's
  alone, until a second application writes the same.

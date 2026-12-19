Contract: the browser's addresses, each page's path and query as temper's address codec reads and prints them; the addresses people bookmark and share, the links temper printed before (notifications, old inbox links), the TUI's approval tab and the public pages' readers depend on them.

# The browser's addresses

The codec is `temper-client-domain-forge`'s `address` module, step code,
total and bounded: `parse` reads a path into a place, `print` prints a
page's address from it and `me`. Moving between addresses, history and
focus are the shell's ([`README.md`](README.md)).

## Each page's path

| Page | Path |
|---|---|
| `Inbox { filter }` | `/<project>/needs` for a project, `/needs` across projects, with the filter's query |
| Open need | `/<project>/needs/<key>` for a project, `/needs/<key>` across projects, with the list's filter and card selector below |
| Decided for you detail | `/<project>/needs/decided/<number>` for a project, `/needs/decided/<number>` across projects, with the list's filter and decision identity below |
| `Home { project }` | `/<project>` |
| `AllHome` | `/home` |
| `WorkOverview { project }` | `/<project>/work` |
| `Changes { project }` | `/<project>/changes` |
| `Waits { project, filter }` | `/<project>/waits`, and its filter's query: `kind`, `mine=1` and `due`, in that order |
| `Tasks` | `/<project>/tasks` and `/<project>/tasks/<task>`, with the list's picks in the query and bare `raw` for the detail's Raw transcript |
| `Settings { project }` | `/<project>/settings` |
| `Repositories { project }` | `/<project>/settings/repositories` |
| `Models { project }` | `/<project>/settings/models` |
| `Builders { project }` | `/<project>/settings/builders` |
| `Role { project, charter }` | `/<project>/settings/roles/<charter>` |
| `Rule { project, kind, number }` | `/<project>/settings/rules/<kind>/<number>`, the kind 1 or 2 |
| `Ask { project }` | `/<project>/ask` |
| `Tell { project }` | `/<project>/tell` |
| `Talk { project, task }` | `/<project>/talk/<task>` |
| `Goals { project, filter }` | `/<project>/goals`, and its filter's query |
| `Team { project, role }` | `/<project>/team`, and `?role=N` for `Some(N)` |
| `Adopt { project }` | `/<project>/adopt` |
| `Chats { filter }` | `/chats`, and its filter's query |
| `NewChat` | `/chats/new`; a query, `?draft=1` among them, dropped |
| `Chat { task }` | `/chats/<task>` |
| Standalone handed HTML reader | `/chats/<task>/files/<number>/preview` |
| `Task { task }` | `/tasks/<task>` |
| `Work { task }` | `/work/<task>` |
| `Accounts` | `/accounts` |
| `Told` | `/told` |
| `Remembered` | `/remembered` |
| `Members` | `/deployment/members` |
| `Limits` | `/deployment/limits` |
| `Welcome { step }` | `/welcome`, and its step's query |
| `Forges` | `/forges` |
| `ConnectForge { forge }` | `/forges/connect`, and its choice's query |
| `ConnectModel { way }` | `/accounts/connect`, and its way's query |
| `Authorize { query }` | `/oauth/authorize`, and the query as the address carried it, within jig's bound on an authorization's query |
| `Approve { code }` | `/terminal`, and `?code=` the code as shown, `WDJB-MJHT` |

`<task>`, `<number>`, `<charter>` and `<kind>` are decimal, with no
leading zero but `0`'s own, and past their type no number; `<project>` is
the project's name, as `me` spells it (below). A later page's path comes
with it, in this shape (`/<project>/board`); a later page at a new first
segment adds its word to temper's reserved names (below).

## The public pages

| Page | Path |
|---|---|
| `PublicProjects` | `/public` |
| `PublicBoard { project }` | `/public/projects/<project>` |
| `PublicTask { project, task }` | `/public/projects/<project>/tasks/<task>` |
| `PublicLandings { project }` | `/public/projects/<project>/landings` |
| `PublicLanding { project, task }` | `/public/projects/<project>/landings/<task>` |

Here `<project>` and `<task>` are public identifiers, 16 lowercase
hexadecimal digits (jig's `domain/people/public-reading.md`), never
numbers. A path under `/public` that does not read as its canonical
form is `/public`. Anyone, signed in or not, sees the same page at each.

## The rules

- **A preview's address** names the chat and its handed-file number,
  never a name, worker, credential or grant. Both print as decimal and
  read as the codec's bounded ASCII decimal with no leading zeroes except
  `0`, overflow refused. The page listener and the reader read these
  segments by one shared helper of `temper-client-protocol-wire`,
  ignoring the query and accepting a single trailing slash. A valid
  address selects a reader, not evidence that the file exists.
- **A project's address is its name:** every page of a project is under
  its name, `/fabrig`, `/fabrig/changes`, `/fabrig/tasks/12`,
  `/fabrig/needs`, never its number.
  - *Read:* a first segment no fixed page holds is read as a name when
    it is in jig's shape of a project's name, its tail read as a
    project's page's; a segment out of that shape, or a tail no
    project's page has, is a path that is no page. The name is resolved
    once `me` is read, the main empty and busy until then. It is looked
    up among `me`'s projects as jig compares names, ASCII's case, the
    names being ASCII: found, the page opens at that project and the
    address is replaced with the printed one where it differs,
    `/Fabrig/changes` with `/fabrig/changes`; not found, a project the
    person is not in or a name a rename left behind, it is a path that
    is no page.
  - *Printed:* a project's page prints at the name `me` holds for its
    number; a project `me` doesn't list has no named page. The browser's
    address, the links' hrefs and the terminal client's link to the
    browser all print from the `me` the pages draw from; only the
    inbox's old numeric links below may still show a number before it
    can be resolved.
  - *Renamed:* `me` bringing a project's new name replaces the open
    page's address with the new one, and the links' hrefs print it.
  - *Not a project's:* jig refuses as a project's name each word temper
    gives it as reserved, the first segments of temper's own addresses,
    so that `/home` is always All projects' Home. The list is
    `temper-client-protocol-wire`'s (`temper/crates/temper-client-protocol-wire/src/lib.rs`):
    the client's `needs`, `home`, `chats`, `tasks`, `work`, `accounts`,
    `forges`, `deployment`, `welcome`, `terminal`, `told`, `remembered`,
    `oauth` and `public`, and the server's routes `jig`, `bundle`,
    `robots.txt`, `sw.js`, `manifest.webmanifest` and `sign-in`.
- **The root, `/`, opens Home,** never Needs you, whatever waits. It is
  no page's address: `/` whose query sets no field of the inbox's filter
  opens, once `me` is read, `Home { project }` for a person in exactly
  one project, `AllHome` for one in two or more or in none, and for no
  `me`; the address is then replaced with that page's. `/` whose query
  sets a field is an inbox link from before Needs you had its own
  address: it opens Needs you with that filter, its address replaced
  with the printed one, `/?kind=question&goal=9` with
  `/needs?kind=question&goal=9`.
- **The inbox's path selects its project;** `kind` and `goal` stay in
  the query, in that order. `/needs` is the inbox across projects and
  `/fabrig/needs?kind=question&goal=9` filters fabrig's inbox by kind and
  goal. A goal is a decimal number. A kind is `proposal`, `question`,
  `held` or `person-task`. The codec reads fields between `&`, each
  `name=value`, dropping an unknown field, an invalid value
  (`kind=reply`, `goal=07`, a number past its type) or a name after its
  first valid value. A named path's project cannot be overridden by the
  query.
  - *Old links and notifications:* a `project=N` query on `/needs`, on
    a detail below it, or on `/` still selects project N. Once `me`
    names it, that history entry is replaced with the named address,
    keeping the kind, goal and detail. Without a known name, the numeric
    address and its scope stay, never broadened to All projects.
    Sign-in keeps the inbox's return path at either spelling.
- **Only these queries are kept:** the inbox's, the chats list's, the
  goals', the waits', Tasks' picks and transcript mode, Team's role, the
  welcome's step, `ConnectForge`'s choice, `ConnectModel`'s way,
  `Approve`'s code and `Authorize`'s, kept as it came and never printed
  again. Another page's query is dropped, `/chats/7?x=1` replaced with
  `/chats/7`.
- **A need's address names its open card,** not its position in the
  list: the key follows the list's path, and the list's query stays. A
  task key is `<task>` with `at=question-N`, `at=words-N`,
  `at=proposal-N`, `at=held` or `at=person-task` after the list's
  filter, as in `/fabrig/needs/12?kind=question&at=question-8`. A
  question, message and proposal use their own number N: a task can have
  several needs at once. A task key without `at` opens only an
  unambiguous live need of that task. Other keys are
  `approval/<change>`, `proposal/<party>/<number>` and
  `follow/<project-number>/<follow>/<after>`, where `after` is the queue
  entry's 64 lowercase hex digits. An explicit key that doesn't name an
  open card never falls through to another card. Saved
  `finding/<project-number>/<number>` paths return to the list with its
  project and goal filter; `kind=finding` is dropped like any unknown
  kind.
- **A decision's number is local to its project.** The project in
  `/<project>/needs/decided/<number>` (or in a legacy `project` query)
  identifies the decision's project. A link from a list across projects
  prints `in=<project-number>` after the filter; `in` identifies the
  decision without filtering the list on return. An `in` that matches a
  project already selected by the list is redundant and not printed; one
  that conflicts makes the explicit key malformed. Without a project
  from either source, the number opens only an unambiguous match. A
  malformed detail path or explicit key is no page; an absent or
  ambiguous card, once known, returns to the filtered list by
  replacement.
- **Links opening Dashboard** carry `/<project>?view=dashboard`: the
  hint opens Home on Dashboard for that entry and replaces the path with
  bare `/<project>`. Reloading the bare path follows Home's ordinary
  mode rule. `/<project>/work` opens Work, not Dashboard.
- **The chats list's filter is its query:** none for "All", so that
  `/chats` is the list whole; `?state=live` for "Live" and
  `?state=closed` for "Closed", `?state=drafts` among those dropped. A
  `state` that doesn't read as one of the page's, or a field of another
  name, is dropped, and the address replaced with the printed one.
  `/tasks/9?state=live` reads as `/tasks/9`.
- **The goals' filter is its query:** `/<project>/goals` is the list
  whole; `?state=needs` for "Needs you", `?state=live` for "Under way"
  and `?state=ended` for "Ended"; any other value reads as the list
  whole and prints without it.
- **The welcome's step is its query:** none for its first step,
  Welcome, so that `/welcome` is the welcome and decides by the store's
  state; `?at=welcome` for that step asked by its link, which stays on it
  unless the state is whole; `?at=forge`, `?at=model` and `?at=ready`
  for the others. An `at` that doesn't read as a step, or a field of
  another name, is dropped, and the address replaced with the printed
  one: `/welcome?at=done` opens the welcome at `/welcome`. Its Forge
  step adds its choice, as `ConnectForge`'s: `/welcome?at=forge&forge=3`;
  its Model step its way, as `ConnectModel`'s:
  `/welcome?at=model&provider=1&way=key`.
- **`ConnectForge`'s choice is its query:** none at Choose, so that
  `/forges/connect` is the flow's first step; `?forge=github`,
  `?forge=owned` or `?forge=managed`, a kind to make, GitHub, Forgejo on
  this machine or Your Forgejo; `?forge=elsewhere`, a Forgejo elsewhere,
  for a forge added to the configuration by hand; or `?forge=N`, N a
  kept forge's number in decimal. A value that doesn't read as one, or a
  field of another name, is dropped, and the address replaced with the
  printed one. It reads a number, not the deployment's forges: a number
  that names no forge shows Choose.
- **`ConnectModel`'s way is its query:** none at Choose, so that
  `/accounts/connect` is the flow's first step; `?provider=N&way=W`, N
  an LLM provider's number in decimal and W `sign-in`, `program` or
  `key`, in that order, for the way of that kind its provider offers.
  The two go together: one without the other, a value that doesn't read
  as its field's, or a field of another name, is dropped, and the
  address replaced with the printed one. It reads a number and a kind,
  not the configured providers: a way they do not offer shows Choose. A
  sign-in's way may add its sign-in's source, `&source=S`, S a source's
  number in decimal, once the sign-in is answered, its history entry
  replaced: `/accounts/connect?provider=1&way=sign-in&source=7`. A
  source on another way, or one that doesn't read as a number, is
  dropped as above.
- **The approval page's code is its query:** `/terminal` is the page
  asking for a code, and `?code=WDJB-MJHT` carries one, the code as
  shown, four letters, a hyphen and four. The codec reads the first
  `code` field whose value reads by jig's `ApprovalCode::parse`: eight
  letters of the code's alphabet in either case, hyphens and spaces
  ignored, within 32 bytes, with no percent-decoding; it drops one that
  doesn't read, one named again after it and a field of another name,
  and the address is replaced with the printed one:
  `/terminal?code=wdjb-mjht` with `/terminal?code=WDJB-MJHT`,
  `/terminal?code=AEIO` and `/terminal?x=1` with `/terminal`; so is a
  code whose read answers a `typed` ask, which only a typed code
  approves. Its printing, `print_approve`, `/terminal` for none, is the
  shown form, upper case, and the only one: the TUI makes its tab's
  address from the engine's address and this path alone. The place is
  no page's address, as `Authorize` is none: the pages' links never lead
  to it, and the person reaches it by the address alone. The code is no
  secret, and the server's `Referrer-Policy: no-referrer` keeps it from
  any other site the page might link to.
- **A path that is no page** opens Home as the root does, and the
  address is replaced with that Home's. `/projects/<n>/…`, a project's
  address before its name was, is one: nothing reads it. The codec never
  prints a path under `/jig`, `/bundle/`, `/test/` or
  `/forges/N/github/`, temper's routes for GitHub's steps, nor
  `/robots.txt`.

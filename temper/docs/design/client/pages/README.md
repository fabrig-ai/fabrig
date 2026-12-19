# temper's pages

## Purpose

What each of temper's client pages shows and lets a person do, the same
in the browser and the terminal: Home, the project's work and its lists,
a piece's and a task's pages, Needs you, chats and Ask temper, the team,
the welcome, accounts and settings. They serve the person whose work
temper runs; the shells draw the tree the view builds from them. A chat's
own page is its sub-area, [`chat/README.md`](chat/README.md).

## Ideas

- **An address is a page.** `Address` names every page. A page opens the
  watches and reads its parts need while it is open, and leaving it
  releases them. A project's page exists only for a project `me` lists.
- **No answer, no claim.** A page says a list is empty only once its read
  answered with its value; a transient end is asked again on the
  client's backoff; until a whole answer comes, the page keeps what it
  last knew, and only a whole answer replaces it, whole.
- **A budget per open:** a cold open is the stream, then one batch of
  every read and watch the frame and page need (`pages::work::BUDGET`).
- **Home** is a project's first page. While its first steps are left it
  shows To begin: the repository and a first chat, computed from what the
  project holds, Skip the one thing kept, by the engine, per person and
  project. Then two modes: Brief, the status agent's points of what
  landed since the person's last sitting, and Dashboard, tiles, In
  flight and recent landings; the read mark picks the mode. Home on All
  projects joins the person's projects.
- **A piece of work** is a work root whose recipes are a way's, a chat
  excluded. Work lists those in flight, then ended work newest first;
  Goals, Changes and Waits are its other lists. What needs attention is
  decided once, the same on Home and Work. Landed means reached the
  landing branch.
- **A piece's page** (`Work { task }`) shows its parts and a timeline;
  **a task's page** (`Task { task }`) draws by kind: a goal with its
  report and needs, a milestone with its goals, a change with its steps
  and gates, an agent with its conversation, a job with its output.
  **Tasks** is the census of live agents and jobs, with a transcript.
- **Needs you** lists the decisions and work waiting for the person,
  across projects or filtered, each with why it reached them; Decided for
  you, with Overturn; Only you, their own logins signed out or expiring.
  **Tell temper** files a person's words as a finding for the area's
  owner, else the triager, else the project's owners.
- **Chats** lists the person's chats; **Ask temper** is the first chat,
  started from template 5 alone; **Talk** is a talk with a standing role;
  **Team** shows areas, their owners, roles and people.
- **The welcome**, by the store's state, offers the playground or a set
  up of Forge, Model and Ready; Ready makes the first project and adopts
  its repository. A model is tried once an account becomes usable.
- **Accounts and Settings:** Accounts and Connect a model; How work runs
  (ways, what reaches you, rules, follows, budgets, Delete), Repositories,
  Models and Workers; a role's or a rule's page. A proposal of settings
  is a card for those who may decide it.
- **Unreleased pages,** Remembered and Told, open only behind their flags.

## Invariants

- No page claims absence before its read has answered with its value;
  reads answering again, with nothing changed in the store, draw the
  same text.
- Leaving a page closes its handles; a page left keeps no watch.
- What the client keeps of needs (Later, answered lines, refused
  answers) is the session's, bounded, never a stored record.
- To begin is computed; a skip holds on every device.
- A held card leads with why it is held; a card never repeats the title
  its from line names.
- Words come from the phrasebook; jig's facts keep jig's words.

## Edges

- **jig's client:** the reads, watches, documents, inbox and acts every
  page uses.
- **The forge's side** (`temper-client-domain-forge`, the client forge
  area's [`../forge/README.md`](../forge/README.md)): forges, status, changes,
  parts, decided, dismissals and ways.
- **The engine:** the status agent writes the brief; the triager groups
  findings; the trial runs a model's check.
- **The shells** draw the view: the browser's paths are the web area's
  ([`../web/README.md`](../web/README.md)), the terminal's pages the
  TUI's ([`../tui/README.md`](../tui/README.md)); the client's frame and
  routing are [`../README.md`](../README.md)'s.

## Decisions

- One Home in two modes, from the read mark, not kept per device, so a
  reload, a laptop and a phone agree; a separate dashboard page turned down.
- A project's Home draws neither Needs you nor Decided for you: they stay
  on Needs you and Home on All projects.
- Needs you leaves standalone findings out; a question about a group
  counts once.
- Skip is kept by the engine, not the browser, so a phone doesn't show
  what a laptop skipped.
- A piece's page reads jig's task timeline, not `History`, which holds no
  hold's placer, words or answered needs.
- Ended work comes from jig's ended work-root index, not the landing log.
- The client starts a model's trial: the engine sees no account become
  usable, and ctl must not spend a turn.
- Later and answered lines are the session's: no store record.

## In the code

- `temper-client-domain-forge`: `Address`, its filters, parsing and
  printing.
- `temper-client-domain-pages`: `pages::Pages`, `step`, `Act`, `Budget`,
  and a module per page (`home`, `all_home`, `work`, `goals`,
  `milestone`, `task`, `tasks`, `inbox`, `needs`, `decided`, `only_you`,
  `tell`, `chats`, `chat`, `team`, `welcome`, `connect_model`,
  `accounts`, `how`, `models`, `builders`, `remembered`, `told`).
- `temper-client-domain`: the routes and `Unreleased`; its tests hold the
  pages' tables.
- `temper-client-view` (root, frame), `temper-client-view-work` (work,
  needs, chats), `temper-client-view-setup` (welcome, accounts, settings,
  team), `temper-client-view-parts` (cards), `temper-client-view-words`
  (words, paths, look).
- Worlds: `temper/tests/client` and `temper/tests/client-browser`.

## Contracts

- [`address-contracts.md`](address-contracts.md): the query forms of the
  Waits, Goals and Tasks addresses and a piece's page's address.

## Open questions

- Dashboards a person describes, with metrics, as settings.
- Findings on a page of their own.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).

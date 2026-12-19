# temper's client: unbuilt

What the client area's old documents and drafts asked for that the code does not build, one item a line, with the document it came from; and the questions they left for the user.

## The client

- The line terminal's kept-key index is bounded by the request table's count, but the native store's byte limit does not bound the decoded record count, so an excess distinct kept key fails an `expect` in `temper-client-shell-terminal` and aborts the process where jig should refuse the store (line.md's status file).
- A project's Board as a page of its own, a `Board { project }` address with its reordering; only the public board has an address (engine.md's status file).
- `temper-client-walk pages` was to remove the numbered pages of a journey directory with no `walk`; it leaves every directory whose walk doesn't start `walk 2` untouched (journey-writer.md's and journey-walks.md's status files).
- A test, or a walk on record, of each confirmation sheet: Escape and the keeping act on Close, Start over, a goal's Close, Accept and Reject at each width, a press while the page updates, and an agent's task's Close, which no walk presses (root.md's status file).
- A walk through a goal's planning, a live report and its delegate tasks, Pause, Resume, a message and Close, in the browser tier and on a box; the fake box's model writes a report only for the first chat's goal, with no delegates (testing.md's status file).
- A proof in a browser and a real terminal that long messages read whole and the over-bound composer behaves, and a fresh walk of the reported browser history (view.md's status file).
- The TUI's lib tests within the 40 ms guide: 98 of 446 in `temper-client-tui` and 229 of 489 in `temper-client-shell-tui` count past it, a third of each test's count spent preparing the stock limits and words (testing.md's status file).
- The domain's tests that build a `Domain` moved into the pages' crate, driving a page through a stand-in `Routing` (domain-crates.md).
- The view's words reading accounts and `me` through `pages::Root` rather than `&Domain` (`words::accounts::mark`), so a change to the root rebuilds none of the view's words (domain-crates.md).
- The whole-view tests split into their pieces, a page's tests building its page alone through a harness standing in for the view's frame and acts (view-crates.md).
- A phrasebook per view piece, so that a new phrase rebuilds its piece and the view alone (view-crates.md).
- A journey that starts after a QA recipe, so that a start a recipe keeps is not walked through the client again (journey-walks.md).
- The gallery's states as walks, once a world reaches them (journey-walks.md).
- A person's recorded file printed across layouts, with no build of the deployment's commit (journey-walks.md).
- temper running the journeys' writer itself, and the playground's `story-a.log` made by a test rather than kept (journey-walks.md).
- The TUI's modules not yet read for facts re-derived from the root (its chat's reading and run end, changes pane, copy, welcome, starting and choices), and a check holding the rule that a fact both views draw is the root's (the shared-layer draft).

## The surfaces and the whole story

- Home on All projects: owners' Now on a project's row, tiers, follow parity and an "owned" chip, red when it needs the person; Decided for you naming who decided; cards naming who asked; the brief written from owners' Nows (the surfaces draft and its status file).
- Needs you: a need's from line naming its goal, role and asker; an approval as a sign-off by path, a path set's why naming its paths; who can still sign on the phone's from line and in Work's table of changes to sign; Only you naming who uses an expiring login; an approval's table of files with their counts and its chips for CI at the head and its repairs (the surfaces draft and its status file).
- Talking a need through from the terminal: a command on a need's card that opens a conversation with whoever asked (the surfaces draft).
- Approving in place: an approval or a sign-off given from Needs you and posted on the forge as the person, rather than one tap to the forge's review page (the surfaces and whole-story drafts).
- Team: a role's card giving the rules kept with its charter and what wakes it with its branch, check, paths or purpose; a person's line saying what they can still sign; the "Open" column; the next step's card with suggested areas (the surfaces draft and its status file).
- How work runs: "History · N changes" and the next step's suggestions (the surfaces draft and its status file).
- Deployment: the deployment's members listed, and the configuration's limits shown and changed by an owner (the surfaces draft and its status file).
- The brief saying what became of a word filed through Tell temper (the surfaces draft and its status file).
- The TUI's launchpad showing an approval's size on its row ("checked · +142 -18 in 4 files"), and a chat's question saying its reason (the surfaces draft and its status file).
- Marks saying who acts on each chip, as the path's marks do (the surfaces draft and its status file).
- The gallery's states for a red "owned" and a project's Home at the standing roles' step (the surfaces draft and its status file).
- The surfaces' journeys: Home to a need, answered; Team to a role, then Talk; a design session to `/goal`; a talk with a role that adds a rule (the surfaces draft).
- Only you's other kinds, and what waits on a login, which wait on reads (the whole-story draft's execution file).
- Being told by mail, and the digest; a sign-off's push (the whole-story draft's execution file).
- A goal across two projects' repositories, with a draft of its own (the whole-story draft and its execution file).
- The whole story walked on a box through `temper ctl`: Pair, Team's path rule, what reaches a person, standing roles and follows, each step's part (the whole-story draft and its execution file).
- The pilot: vsr, vsr-rs and cowsql adopted on dev.fabrig.ai, vsr's protocol core waiting for a sign-off, Prover owning vsr's tests and triage, vsr-rs following vsr with Porter owning it, and a week of the person's use (the whole-story draft and its execution file).
- From the mockups' audit: raising a role's budget for one week alone, pausing it until a day, "Remind me tomorrow", nudging a person, sign-offs by named people or overlapping groups, inviting a person from the client, suggestions backed by counts, a budget's week starting on a set day, a tier on a schedule, and when a login ends from its provider (the whole-story draft).

## Questions

- Question: on a close's sheet, should a moved delegate's own tasks leave the count of tasks cancelled? jig's impact has no count per delegate, a protocol change; default, they stay in the count (root.md).
- Question: should a page keep where the client was, the composers' words and a form's values across a restart, as temper's own records beside the small store? Default, none; the client opens at the inbox (root.md).
- Question: approval between hosts and managing sign-ins: a deployment at a name, Google on the web, the code typed with the ask's origin and age shown, and a web list of a person's sign-ins, each ended from there? Default, loopback, approved by a browser signed in by the printed link or Google's way (sign-in.md).
- Question: should a failed link fall back to a live cookie? Default, no; reload to use the cookie (sign-in.md).
- Question: when does temper stop taking a link in the route's form and answering its `GET` with the page? The user decides; default, both taken (sign-in.md).
- Question: the forge as people's sign-in provider, temper's routes running the forge's OAuth flow and asking jig to mint a credential, with a flow of its own for a terminal? Default, the deployment's link only (sign-in.md).
- Question: a message past `long_text` on a deployment with larger models: its read ends and says so, or `long_text` and `document_bytes` grow with such a profile, or the engine stops a page at a client's bound? Default, its read ends (view.md).
- Question: a new chat's first words take up to the engine's 131,072-byte spec, but the composer stops at 106,462 bytes on a box; default, one bound for every composer (view.md).
- Question: keeping an edit past `long_text` whole across a new drawing and in the terminal; default, the bounded prefix and count, with Send disabled while any lies beyond (view.md).
- Question: a time's moment on demand, as a hint on an "ago"; default, none (view.md).
- Question: which repository is a project's home in the switcher, read from the project's document or a new fact of `me`'s (a protocol change)? Default, the first listed stands in (view-navigation.md).
- Question: the rail's "N+" says more follows of needs or updates alike; default, "N+" (view-navigation.md).
- Question: the rename's form as the mock draws it, its name selected on opening, the menu folded on closing and a "Renamed" toast; default, none of the three (view-navigation.md).
- Question: the switcher named "Project: NAME" apart from its summary's words; default, NAME until skein's disclosure carries a label of its own (view-navigation.md).
- Question: the terminal's forge-key hint, `temper ctl forge replace N FILE`, lacks the client directory and `--key`; default, the browser's paste or a complete ctl call from its help (line.md).
- Question: the terminal's refusals, link instructions and help still name `temper-box serve`, and the used, expired and unknown answers keep generic refusal words; default, as they are until a wording change covers them (line.md).
- Question: two terminals on one client directory share its token and overwrite its small store; default, not supported and not detected, a lock the candidate (line.md).
- Question: a fresh link from the client; default, the person runs `temper-box open` with the last link, whose refusal makes serve print a fresh one (line.md).
- Question: a key typed in the terminal is echoed; default, accepted on one person's machine (line.md).
- Question: the line terminal reprints a page with a recent time each minute; default, as printed, a shell saying every time as its moment the candidate (line.md).
- Question: the line terminal's PgUp and PgDn are lines with Enter, and a chat opens with a fixed 2,880 bytes whatever the terminal's size; default, as it stands (line.md).
- Question: the drive session's TUI at a fixed 80 by 24, no drive of the box with the TUI in front, and the browser's quiet spell of 2 seconds bounded at 30; default, fixed until a case needs another (drive.md).
- Question: a load the browser turns into a download is reported as a document and restarts the list of requests; default, so (drive.md).
- Question: a `forge` line on the box's fake GitHub committing through its git data API; default, none until a setup needs GitHub (drive.md).
- Question: the recipes' catalogue as a file, and the bound of eight parents; default, printed by `recipe list`, and eight until a twin's recipe needs more (recipe.md).
- Question: a forge's departures carried by the journeys' world's tab, once a journey walks GitHub's App or install (journey-walks-world.md).
- Question: the playground's group answered in the journeys' world as the box answers it, once the composition no longer lays its handover before its start (journey-walks-world.md).
- Question: comparing the box's `mark` with the world's page by their accessible text, to check that a world draws what a box does (journey-walks-world.md).
- Question: what only one view shows, the TUI's context in use and its working row's time and background commands, shown on the web too? The user's look (the shared-layer draft).
- Question: `/chats` or `/resume N` for Where you left off; default, `/chats` (the surfaces draft).
- Question: Needs you on a wide page as a list with the first card open, or one card at a time; default, the list, one at a time on a phone (the surfaces draft and its status file).
- Question: a project's repositories at How work runs' foot or in Deployment; default, How work runs (the surfaces draft and its status file).
- Question: the drafter on the web as well as in the terminal; default, both (the surfaces draft and its status file).
- Question: one brief across projects, written per person: which project's period funds it, which project its task belongs to, whether it may read other projects' Nows; default, one brief a project, joined on All projects (the surfaces draft and its status file).
- Question: being told by Web Push to an installed web app, or by mail, as the default (the whole-story draft).
- Question: goals across projects, whose changes land in two projects' repositories under one authority (the whole-story draft).
- Question: a role's default model and budget, per stock way (the whole-story draft).
- Question: follows across deployments or forges; later (the whole-story draft).

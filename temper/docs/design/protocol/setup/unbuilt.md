# The forge's setup: unbuilt

What the setup's, the box's and the playground's old documents and drafts asked for that the code does not build, one item a line, with the document it came from. The maps: [setup](README.md), [box](box/README.md), [playground](playground/README.md).

## Setup

- A connected Forgejo made managed by "Connect as its admin", reconcile taking the connected user over as its bot when its full name carries `temper:bot`: the engine refuses the act *not taken* on any forge but a managed one (reconcile.md's status).
- An owned forge made managed, its directory then run by the person (the setup's README, Later).
- For an owned Forgejo, `forge sign-in` prints a command with neither Forgejo's binary nor its `--work-path` and `--config`, so it works only with those supplied, and `temper help server` does not say so (owned-sign-in.md's status).
- "New repository" on a connected owned or managed forge's card, the general form of the first repository's flow, with the same fields and `Create`; the client offers no such action (owned.md's status; the setup's README, Later).
- The GitHub App's statuses and actions asked with write, so that a project landing by turn has its gates dispatched and its receipts posted; `skein-forge`'s App asks both as read (github.md's status).
- A recorded run showing a managed Forgejo's hook delivering to the engine (reconcile.md's status).
- A test that a managed forge's hook that delivers nothing leaves polling working: `a_managed_forge_whose_hook_delivers_nothing_stays_connected_and_keeps_reading` asserts no read (reconcile.md's status).
- A fresh box walked through the reference case's steps 1 to 6 with no override and no settings change beyond the reference's charters and template (init.md's status).
- The reference's combined project settings applied by an after-landing walk, the stage-one description asking for the project's main-only rule beside the deployment's two (the setup's README, Later).
- The TUI's fresh-box terminal check after landing: local sign-in with nothing pasted, then the pasted-link and browser-approval fallbacks, refusal and asking again (the setup's README, Later).
- Sign-in links for several members, or for a pasted App, needing a family of links and an owner's evidence; today a box's sole-owner link alone (the setup's README, Later).
- One progress percentage across both fetched binaries, from sizes pinned beside their digests (the setup's README, Later).
- Claude Code's real download walked once, the pinned URL, digests and sizes meeting `downloads.claude.ai` (the setup's README, Later).
- Agents' programs in contained trees, so a serve the box closes ends the programs its agents started in groups of their own (the setup's README, Later).
- CI's jobs isolated from the box's user, so an owned forge may run a stranger's pull request (the setup's README, Later).
- Provisioning at adoption: a repository in a person's own namespace made without the person (the setup's README, Later).
- The forge as people's sign-in provider for several members (the setup's README, Later).
- A process story run, with results recorded, of `ui-restart-red`'s five repaired stories: the CSV landing, the playground copy's source read, the person's plan change, the person's change and the setup and removal cuts (testing.md's status).
- The fresh box's story reading `serve.log` too for the link file's secret, not only stdout, stderr and `box.log` (testing.md's status).
- Question: whether GitHub refuses a merge through its API that brings a workflow change when the App lacks the workflows permission (github.md).

## Box

- A long-running owned-forge Claude Code landing story rerun live after the orderly-stop fix, establishing that no descendant survives the box's stop (the setup's README's status).
- The hangup and rebind and the Linux killed-box stories observed at the process tier's runtime, within its budget (testing.md's status; the setup's README, Later).
- The combined walk of the `ui-repo-link-2` request: 1440 pixels wide, the default runner, a restart, a moved temper port and a pseudo-terminal hangup (box.md's status).
- A real `temper box` on a real terminal, run by the user or as a story under a pseudo-terminal reading the link's OSC 8 (box-supervision.md's status; the setup's README, Later).
- An owned forge's notice naming the paths of the person's read and write header files, not their login alone (box-supervision.md's status).
- A fetch line from a group already started, running its fetch again, kept from the terminal as well as named and dropped (box-supervision.md's status).
- A test holding a browser's early connection waiting in the clients' listener's backlog and then signing in (box-link-first draft).
- `temper-box init` flags of their own, `--welcome` and `--playground`, for a deployment that wants some of the box's parts and not others (serve-without-box draft).
- The deployment's own UX: what `temper-box init` alone writes and says, and how a server is set up (serve-without-box draft).
- Question: a progress page the box would serve while it starts, then hand the port to serve; the user chose the printed link for now (box-link-first draft).
- Question: whether the terminal's error lines keep their time of day; the user may prefer none (box-link-first draft).
- Question: Forgejo on this machine is offered from the deployment's `owned` read, which asks the box; keep it, have `owned` read the document alone, or have the engine list an offered owned row at a first run (serve-without-box draft).

## Playground

- git's smart HTTP on the fake forge (the setup's playground.md's status).
- A real forge ended by its removal no longer refusing `StartPlayground`; today any kept record, ended among them, refuses it until erased (the setup's playground.md's status).
- The playground's project limited to the scripted model, so no real provider's account serves it (the setup's playground.md's status).
- A test of the first run into the playground and out by its reset, of a reset cut by the box's death, and of GitHub going on after a restart, on the fake backends (testing.md's status).
- The playground forge's links shown as text (temper's playground.md's status).
- The browser playground released with temper: a release's build calling `scripts/bundle.sh --playground`, the site and the help linking it, a private preview of `main` (temper's playground.md's status).
- Whiteboard's browser download, memory high water and longest slice measured (temper's playground.md's status).
- Whiteboard's native heap at arrival held in the gate, and story A's high water in the one-process world, whose test stays ignored (temper's playground.md's status).
- Whiteboard walked by hand in Firefox and Safari, within bars, and published; a test that fails a world in a browser (temper's playground.md's status).
- A passing run of the pair walk in Chromium, measured and reported (temper's playground.md's status).
- Pull the plug: a button that kills the service or cuts the power, then shows temper recover (temper's playground.md, Later).
- Saving the browser's world across a reload, in IndexedDB (temper's playground.md, Later).
- The playground forge's pages, a pull request's diff in the page (temper's playground.md, Later).
- The reference case's acts as stories, and journeys recorded on the browser playground (temper's playground.md, Later).
- Phones, once desktop browsers are well supported (temper's playground.md, Later).
- The client's placeholder on the page in place of the frame's line (temper's playground.md, Later).
- Byte bounds counted alike on every build, so a story may come near a bound and still replay alike (temper's playground.md, Later).
- Question: what the start's heap grew by before its bound, and whether that growth stands (temper's playground.md, Later).
- A dated history in Whiteboard's repository, once the fake forge's seed takes commits with authors and dates (lived-in-playground draft).
- An approval in the story, once the playground's forge serves a review page (lived-in-playground draft).
- A budget's hold in the story (lived-in-playground draft).
- Outside issues taken in by the Triager by itself (lived-in-playground draft).
- Seeded worlds for testing: a test starting any world from a seed of its own (playground-seed draft).
- A box restarted while the playground runs keeping it, the fake forge's state kept by its image (playground-seed draft).
- Question: the name `whiteboard`, generic on purpose; the user's to change (lived-in-playground draft).
- Question: lighter mid-tour dialogs in place of a step's dialog covering what it points at (lived-in-playground draft).
- Question: the memory and slice bars for a desktop browser, at about 1.5 times what Whiteboard measures, or reported until a second story (temper's playground.md).
- Question: the browser playground's address, its frame's mockup and its crate's name (temper's playground.md).

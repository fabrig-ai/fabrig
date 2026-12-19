# The playground

## Purpose

A person's first run offers the playground: temper already at work on
a small project, `whiteboard`, on a fake forge with a scripted model,
so the person sees what temper feels like before setting anything up.
It runs in a box, and whole in a visitor's browser with no box. It
serves the welcome and the person trying temper.

## Ideas

- **A fourth forge mode, fake.** temper's fake Forgejo, run from its own
  binary, set up as an owned forge is: a handover, reconcile making the
  bot, adoption. Its git is a route of temper's own binary; its CI
  answers each push itself; it has no runner.
- **Ordinary records.** `StartPlayground` makes a fake forge's record,
  the deployment's scripted account and the project `whiteboard`, and a
  `Playground` row naming them; `EndPlayground`, its reset, removes the
  project, the forge and the account in that order, the row reading
  *resetting* at each step. After the arrival nothing of it is special:
  the engine hears the fake's deliveries and polls it as any Forgejo.
- **The seed and the laying.** Whiteboard's arrival (a milestone half
  done, a fix in CI, a change landing, pieces landed, chats) is a seed
  of typed facts that `temper-fake` expands from its screenplay. The
  laying takes each number from the counter that keeps it, builds every
  row from its owning domain's record type, and commits them in one
  commit; the forge's state is built at the same numbers. The engine
  carries none of the story.
- **Opened by a restart.** The start makes the account, the project and
  its uses by acts; serve then stops its root, lays, writes the fake
  forge's image and exits 75; the box starts it again on the laid rows.
  The row, laid *laid*, turns *running* once the fake forge connects.
- **In the browser.** `temper-playground` composes the shipped engine,
  worker, jig's store, smith's agents, the fake LLM, forge and git on
  skein's simulator in a Web Worker, with temper's web client on the
  page; its world lays in memory and starts its service again. No fake
  branch in product code: only the composition differs.
- **Tours,** pair on a change and run a milestone, are the browser's
  alone, data beside the story; the terminal reads the project as any.
- **Bounded and offline:** the browser's documents give capacities just
  big enough for the story; once loaded the page fetches nothing.

## Invariants

- `StartPlayground` is refused *not offered* while any real forge is
  kept, while the row reads *resetting*, where the welcome is off, or
  where the deployment has no playground's configuration (outside a
  box); a real account alone does not end the offer.
- The playground has no ended state: its only end is its reset, after
  which it is offered again while no real forge is kept.
- A fake forge keeps nothing across its starts but its handover and its
  laid image; reconcile makes its bot again at each start. So a box
  started again while the playground runs resets it, and the person
  meets the welcome.
- A start or a reset a restart cut short ends whole: a *starting* row is
  reset, and a reset's acts lost are made again.
- The browser's world lives while the page does: nothing is saved, and
  a failure offers the session's log, which replays natively as a test.

## Edges

- **The box** runs the fake kind's group when serve asks for it
  ([box](../box/README.md)); the setup host takes its handover and
  reconciles ([setup](../README.md)).
- **The engine's store and domains** own every laid row; skein's fake
  forge builds the forge's part from facts.
- **The clients:** the welcome offers it; the deployment's page shows
  its forge; the web client draws the tours.
- **skein's playground kit** runs the world in a worker and carries the
  client's transport to it.

## Decisions

- Laid, never played: playing the history took too long at arrival;
  the restart is the path every restart already proves.
- The account, the project and its uses stay acts: the key is a secret,
  never a row, and jig's checks would be repeated.
- The adoption's bot and hook are not laid: reconcile makes them at the
  connection, as for any adopted repository.
- The box's fake forge is handed the forge domain's image alone; the
  site admin's token is drawn by `forge prepare` after serve asks.
- One story, Whiteboard, for both hosts; tours in the browser only.
- Home at arrival is the Dashboard alone; the status agent stays off.

## In the code

- `temper-engine-domain-forge` (`playground`) and
  `temper-engine-domain-forge-vocabulary` (`Playground`,
  `PlaygroundState`): the row, the start and the reset;
  `temper-engine-domain` (`route/playground`).
- `temper-engine-domain-settings` (`playground/laying`): the rows laid;
  `temper-engine-service-vocabulary` (`laying`): `Lay` and `Laid`.
- `temper-box-shell` (`served/laying`): serve's laying, the forge image.
- `temper-fake` (`whiteboard`, `laid`, `forge`, `llm`): the seed, the
  fake peers' documents; `temper-fake-git`, `temper-fake-git-hosted`.
- `temper-playground`: the browser's composition and the story;
  `temper-playground-page`: the page; `temper-playground-serve-tool`:
  the browser tier's static host; `scripts/bundle.sh --playground`.
- Worlds: `temper/tests/playground` walks the stories natively.

## Contracts

None: the playground is read by the code and its tests alone.

## Open questions

- The memory and slice bars for a desktop browser; reported until the
  user sets them.
- The frame's download link and the playground's address wait for the
  site's design.
- Welcome or straight in for the browser playground: the welcome.
- What the welcome and the guide offer where nothing can be set up.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](../unbuilt.md).

Contract: the forge's routes on temper's clients' listener, which a person's browser reaches from GitHub during a connect or an install, and from a Forgejo for a person's link: their paths, answers, headers and the state that alone authenticates them; GitHub Apps made from temper's manifest, the browsers that follow them, and temper's server depend on it.

# The browser's steps, on the clients' listener

A GitHub connect's browser steps are temper's routes on the clients'
listener (the client's map, [`../README.md`](../README.md)): temper's server asks jig's clients'
component first whether it claims a path (jig claims `/jig/...`), then
routes `/forges/N/github/...` and `/forges/N/link`, N a number in
decimal, then serves the browser's bundle. GitHub, or for a person's
link a Forgejo, sends the person's browser to them, and
nothing of temper's client calls them. Every other path, the client's
`/forges` and `/forges/connect` among them, is the bundle's
([`../web/README.md`](../web/README.md)).

| Route | What it does | Answers |
|---|---|---|
| `GET /forges/N/github/manifest?state=S` | temper's page for that state, rendered from what the setup's host's `Manifest` run answered, the form's target and the manifest, and held with it, at most `page_bytes`: one form, the manifest its hidden `manifest` field, escaped as an attribute's value, posting temper's manifest to `WEB/settings/apps/new?state=S`, the person's own account's, which posts itself as the page loads; a browser that runs no script, or one come back to the page through its history, shows instead "temper’s App, on GitHub" and its button "Continue to GitHub", and nothing after it: the page is the new tab's (below); the manifest's redirect and setup addresses are whole URLs on the clients' listener, `http://LISTENER/forges/N/github/redirect` and `http://LISTENER/forges/N/github/setup`, and its `url`, the App's homepage, `http://LISTENER/` | `200`, the page |
| `GET /forges/N/github/redirect?code=C&state=S` | `Convert`: the code exchanged for the App's id, slug and key, each kept before the browser is answered, and its user; the App's hook points at `https://SLUG.invalid/`, so no webhook secret is kept on GitHub; then `Install` for a fresh state, held with the connect's `back`, whose link answers the browser, and the forge connects | `302` to the install page, `Install`'s link for that state |
| `GET /forges/N/github/setup?installation_id=I&setup_action=A&state=S` | `Accept`: the installation checked and accepted, then the forge's installations handed to its component again | `303` to the state's `back`, where a request named one; with none, as every client's way now has, `200`, the new tab's end, a short page: "GitHub is connected", "temper has the installation; you may close this tab.", and nothing after it |
| `GET /forges/N/link?code=C&state=S`, or `?error=E&state=S` | a person's link's return, a Forgejo's alone ([`../../domain/forge/adoption/README.md`](../../domain/forge/adoption/README.md)): the state's start matched, the code exchanged at the forge's API place and its ID token checked, then the evidence held under a finishing code; or the forge's error, the start spent | `200`, the return's page for what it found, `Cache-Control: no-store`; nothing is kept but in memory, and no address is followed |

N is the forge's `number`, WEB its record's `web` address and
LISTENER the clients' listener's address, as temper builds the
manifest from it (the setup's host, [`../../protocol/forge/README.md`](../../protocol/forge/README.md)).

- **The way goes in a new tab** (the look request `github-new-tab`): the page that sends `Connect` or `Install` opens a
  tab of its own in the press's turn, as a sign-in does, and
  names no `back`; the answer's link is pointed in that tab, its opener
  cut, and the manifest's page, GitHub's App and install, the redirect
  and the setup route all run there. A connect with no `back` is answered the whole address
  on the clients' listener, as the terminal's always was; the browser
  points its tab at that address's path and query on its own origin. temper's page
  stays, waiting, and reads how the way ended on the `forges` watch, so
  every end is said on the forge's row (*Each way's end reaches the
  forge's row,* below), and no page sends the tab back. `back` stays a
  field of `Connect` and `Install`, and the routes still honour one a
  request names; no client of temper's names one now,
  the terminal's included.
- **The manifest's page's headers:** `Content-Security-Policy:
  default-src 'none'; form-action WEB; script-src 'sha256-H';
  style-src 'sha256-S'`, H the hash of its one inline script and S
  its one inline style. The script submits the form unless the
  page was reached through the browser's history (its navigation's
  type `back_forward`), so that back from GitHub's form stops on the
  page rather than posting again; `Cache-Control: no-store` and
  `Referrer-Policy: no-referrer`. It loads nothing, runs nothing but
  that script, and may post only to the forge's `web`.
- **The pages' look** is the one of a Google sign-in's endings
  (the look request `outside-pages`):
  temper's mark in a `header`, a link to `/`, then the column, its
  heading level 1, its first act filled (`primary`) and a following
  link quiet (`quiet`). Their one inline style takes the rules of the
  bundle's `files/pages.css`, but the `@font-face` rules, since
  `default-src 'none'` fetches nothing: the system's sans stands in.
  The manifest's page's "Continue to GitHub" is filled, and nothing
  follows it. Each hash, S and H, follows its inline text.
- **The state is the only authenticator.** A route takes no cookie and
  no credential of jig's: the state, 128 bits or more drawn by the
  setup's host for one connect or one install, is good once, for its
  life (`setup.state_life_ms`), for that forge alone. The host keeps at
  most `setup.states` of them, in memory, so a restart forgets them. The routing keeps
  manifest pages and return addresses in separate `setup.states` queues,
  each dropping its oldest entry to make room.
- **Where GitHub's way can't go on,** the route answers a short page
  of its own, temper's mark above one column, as a Google sign-in's
  endings are drawn: its level-1
  heading, why, then "You can close this tab.", a paragraph of its own
  and no link (the look request `github-new-tab`): the page is the new
  tab's, and temper's page, still open in its own tab, says how the way
  ended. Every page of this shell ends so, the `400`, `404`, `405` and
  `503` ones included; the setup route's "GitHub is connected" alone
  says it in its own words. Each with
  `Content-Security-Policy: default-src 'none'; style-src 'sha256-S'`,
  S the hash of its one inline style, `Cache-Control: no-store` and
  `Referrer-Policy: no-referrer`, and nothing is kept. The pages:
  - *Ended:* a state used, unknown or past its life, or a code GitHub
    refuses, is answered `410`: "This link has ended", "It was used
    already, it expired, or temper restarted since. Start again from
    temper.", then "You can close this tab.". So is a run that stops
    otherwise: `Convert`'s `Stop`, whatever its failure, an `Install`
    that stops, and `Accept`'s `Stop`.
  - *Busy at the route:* a call past the `server.connections` room for
    queued GitHub setup calls is answered `503`: "temper is busy; try again."
  - *A request:* GitHub's visit with `setup_action=request` and no
    installation, after a member of an organization who is not its
    owner asked for the App there. Nothing is accepted: the routing
    takes the state's `back` from what it holds (removing it), and the
    setup's host's state is left to the end of its life, since `Accept`
    needs an installation to use it; a later visit with that state and
    an installation is accepted as any other, and answered as one with
    no `back`. The route answers `200`: "GitHub sent a request, not
    an installation", "Only an owner of an organization can install
    temper’s App there, and temper can’t wait for an owner to approve
    it yet: an installation approved later isn’t used. Install it on
    your own account, or on an organization you own.", then "You can
    close this tab.". An owner's approval
    later makes an installation with no state of temper's, a stray; waiting for it is for later.
- **A busy forge holds the visit.** GitHub's setup visit with an
  installation and a state, for a forge whose one run is live, as the
  reconcile after the App's `Connected`,
  which an install straight after a manifest's conversion meets, is held,
  not refused: the routing keeps its call, installation, state and
  `back`, at most `setup.states` of them, and starts its `Accept` once
  the forge's run ends. One held past the state's life
  (`setup.state_life_ms`), or with no room to hold it, is answered `410`
  as ended. An `Install` that meets only the engine's own run on its
  forge can wait in a separate `forge.forges` queue: it starts when the
  forge is free, or ends `setup host: busy` if still blocked at the
  state's life. With no room to hold it, it is refused `setup host: busy`.
- **Each way's end reaches the forge's row** (the look request
  `github-new-tab`): the tab no longer comes back, and temper's page
  waits on the `forges` watch, so every way the new tab's way ends without an installation
  accepted is said as the forge's last connect's line, "The last
  connect stopped: WHY", as a stopped
  `Connect`'s is. The routing says it, for a state it holds for that
  forge (each state a connect's or an install's way drew, held with its
  `back` beside the setup's host's own), and for the forge's latest of
  them alone, the one with the latest life: one a fresh press has
  followed ends unsaid. Its ends, each WHY at most 256 bytes:
  - *Expired:* a state the routing holds passing its life
    (`setup.state_life_ms`) unused, at that moment, not at a later
    visit: "the link to GitHub expired before it was finished". The
    routing wakes for it, the earliest such life among its deadlines.
  - *A request:* GitHub's visit with `setup_action=request` (above):
    "GitHub sent an organization member's request, not an
    installation".
  - *A run that stops:* `Convert`'s `Stop`, the `Install` it starts
    stopping and `Accept`'s `Stop`, for a visit whose state the routing
    held: the setup's host's reason, as a `Connect`'s stop is said.
  - *Busy:* a visit held past the state's life or with no room, or an
    `Accept` the forge's run or `setup.runs` keeps from starting: "temper
    was busy, and the link to GitHub ended".

  It reaches the forge domain as one event, the forge and WHY, which
  keeps it as a stopped run's end (the forge row's `ended`), cleared by
  the forge's next connect or install, or its connecting, as that end
  is; a forge a `Connect` or `Install` run holds keeps its line
  unchanged, since that run's own end follows. A visit whose state the
  routing does not hold (used, unknown, or from before a restart) is
  no way of the forge's now, and says nothing on the row.
- **A visit with no state** to the setup route is GitHub's, after a
  person changed the installation's repositories on GitHub: for an
  installation accepted already it is a refresh, answered `303` to
  `/forges`, the routing handing the root `Repositories` for it so the
  picker lists them again, and nothing reaches the forge's component
  or the store; for any other installation it is refused, `410`, as
  ended. An update's visit with a live state is the same refresh, sent
  on to the state's `back`: GitHub may keep an install link's state
  through Configure to the update it saves, which the row’s "Choose its
  repositories on GitHub" counts on, and which the probe App is to
  show; where it doesn't, the tab lands on Forges.
- **Bounds and others:** a query malformed or past `routes.query_bytes`
  is answered `400`, in the refused page's words and headers; a method
  other than `GET` is answered `405`; a forge the store does not keep,
  or one that is not GitHub, `404`; any other path under
  `/forges/N/github/`, not found.
- **A fixed address with a GitHub forge.** The App's `redirect_url` and
  `setup_url` are those whole URLs on the clients' listener, and
  GitHub's API cannot change them, so a deployment configuring a GitHub
  forge gives its clients' listener a fixed address, never port 0; the
  engine
  checks it at start and refuses to start, naming it
  (the clients' listener, [`../../protocol/configuration/README.md`](../../protocol/configuration/README.md)). GitHub takes
  `http://127.0.0.1:PORT` for both, so a standalone deployment needs no
  public address: the browser that follows the link runs where that
  address reaches ([`README.md`](README.md), its open questions).

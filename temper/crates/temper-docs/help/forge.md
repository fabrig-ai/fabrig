# Forges

Kind: concept

A forge is where repositories live, GitHub or Forgejo, numbered when it is set up or connected; temper connects to one or runs its own, and works only in the repositories adopted from it.

## What it is

- **Its kind:** GitHub or Forgejo.
- **Its number** is its identity, the next one, given when it is set
  up or connected and never given again: another number is another
  forge. `temper-box init --box` writes no forge. A forge's place is chosen
  when it is set up, and kept with the forge, not in `temper.toml`.
- **Its mode,** as `forge list` prints it:
  - `connected`: a forge someone else runs, reached with a credential
    temper holds, such as GitHub through an App;
  - `managed`: a Forgejo someone else runs, connected as its site
    admin: temper keeps the admin's token and makes its own user there
    (temper help forgejo);
  - `owned`: a Forgejo temper runs on its box, with a runner for its CI
    (temper help box);
  - `fake`: the playground's (temper help playground).
- **GitHub's App:** temper reaches GitHub through an App: one of your
  own, by its id and private key; or temper's own, made from its
  manifest in a browser (temper help github).
- **An installation** of the App on an account reaches the repositories
  that account chose. temper works through the installations it has
  accepted.
- **The repositories it reaches:** an accepted installation's on
  GitHub; what the site admin sees on a managed Forgejo. Reaching one
  is not adopting it (temper help repository).

## How it changes

- **Its connection,** as `forge list` prints it: `Not connected`, `Not
  set up`, `Setting up` (then `: fetching`, `: preparing` or `:
  starting`), `Set up failed: REASON`, `Connecting`, `Connected as
  LOGIN (ID)`, or `Stopped: REASON`. GitHub's App connected with no
  installation accepted prints `Connecting: installed nowhere yet` or
  `Connecting: no installation accepted yet`.
- **Made:** `forge setup`, `forge connect`, the client's Connect a
  forge and its welcome make a forge, and `playground start` the
  playground's.
- **Set up:** a box's owned Forgejo is fetched, prepared and started
  with its runner, then makes its first repository with a starter CI
  workflow; `forge setup` adopts it, and the client's welcome adopts it
  into your first project.
- **Connected:** GitHub by its App; a Forgejo by its admin's token, or
  by a user's two tokens: `forge connect forgejo FILE`, FILE a tokens
  file, one `NAME VALUE` line each for `api`, `git` and, for hooks to
  temper's listener, `webhook_secret`; a managed Forgejo can make
  a first repository as it connects, which `forge connect --first`
  adopts.
- **Its installations,** on GitHub: one made through temper's install
  link is accepted at once; one made on GitHub waits to be accepted. An
  installation not accepted prints ` · not accepted · uninstalled at
  the next reconcile`; a suspended one ` · suspended`.
- **Started over:** a set up cut short shows in the client's welcome
  as `not finished`, with Start over, which removes the forge and
  offers the choices again; GitHub's offers Go on first, to the App's
  installation. An owned Forgejo set up again takes its binaries from
  the cache.
- **Removed:** `forge remove FORGE`, or Remove on its row in the
  client's Forges tab in Deployment, at the rail's foot. It ends at
  once and leaves every list; its changes are cancelled, its
  repositories leave their projects, and its
  secrets are erased. An owned Forgejo goes with its directory, its
  binaries kept in the cache. On the forge itself temper undoes only
  what it ran: a managed Forgejo keeps temper's bot and hooks, and a
  GitHub App stays yours, to delete in its settings.

## What temper guarantees

- **temper writes only what it owns:** in an adopted repository, its
  branches under the adoption's prefix, the pull requests of its
  changes, and its goals' issues in the home; elsewhere it reads, and
  comments or posts statuses where its tools ask.
- **No branch is overwritten:** a push extends the branch temper last
  wrote; a branch moved by someone else holds its change instead.
- **A merge names its head:** temper merges a pull request at the head
  its checks passed, and a moved head or base is checked again first.
- **A removal ends whole:** one a restart cut goes on at the next
  start.

## Acting on it

- **In Deployment:** Forges leads to Connect a forge: Forgejo on this
  machine, GitHub, or Your Forgejo. Your Forgejo shows either its admin
  form or its bot tokens, with uncommon fields folded. Setup and GitHub’s
  return open the forge’s row on Forges, with its live progress and
  installation acts. Completion stays there, with a confirmation and
  Adopt a repository for the current project; it adopts nothing itself.
- **ctl:** `forge list` reads the forges, their modes, connections and
  installations; `forge setup` sets up a box's Forgejo; `forge
  connect` connects GitHub or a managed Forgejo; `forge install`
  prints a link that installs the App; `forge accept` accepts an
  installation made already; `forge link-client` keeps or clears a
  Forgejo’s public OAuth2 client ID; `forge link` links your own
  Forgejo account; `forge repositories` lists what a forge
  reaches; `forge remove` removes one. Each verb's arguments are its
  help: `temper ctl help forge`.
- **temper's runs** read adopted repositories with the forge reads,
  write with `effect_forge`, and hear news with `subscribe_forge`.
  A landing subscription watches its branch through restarts, even
  when no task or tier names it.
- **Yourself:** read diffs, reviews, CI runs and logs on the forge,
  at the numbers and links ctl prints (temper help ctl).

A resolver's pull section keeps its pinned pull and content when the base
comparison exceeds the forge client's answer limit, marking the omission
within its byte budget. Review and repair sections do the same; other
comparison failures still fail preparation.

CI repair briefs keep the failed check and the failed step's tail, with a
cut marker. On GitHub this ends at the runner's failed-process line before
cleanup, or at the job's tail if that marker is absent. `read_ci what=checks` names
the resolved Actions job attempt of a failed GitHub check, or says none was
resolved. Pass its head, run, job and attempt to `read_ci what=job`; check-run and
job numbers can differ. The log keeps the diagnostic end, step name and
escaped bytes within the answer limit.

Large pulls can start review: the brief keeps a pull-section prefix within
the agent's combined charter, workspace and rendered host limits.
`[cut N bytes; whole: read_issues]` points to omitted content
at the reviewed head. Instructions, tools and result contracts stay whole;
`hub.charter_bytes` need not be lowered.

A forge read's size error names the exceeded limit and measured bytes;
the serve log names task, attempt, tool and `host-render`. For a large
`read_forge what=compare`, use `read_issues what=pull` for the head, then `read_issues what=pull_files` with
that head and `page=1`; advance while more follows. If a page is too large
or no pull exists, use `read_forge what=file` for directories at both endpoints, then
selected files with `max_bytes`. Forge-client admission busy still retries
through the host.

GitHub job logs follow redirects only to permitted origins. The default
permits its twenty results hosts, `productionresultssa0.blob.core.windows.net`
through `productionresultssa19.blob.core.windows.net`, using TLS on port 443.
An unresolved default host is skipped and named in the serve log; when none
resolves, no job log is fetched. A refused redirect's origin is shown on the
forge's row and logged without its signed path or query. Add an explicit
origin and restart if needed; an explicit unresolved host refuses startup,
and an empty origin list disables job logs.

For another project on an owned Forgejo that is set up, read `forge list`,
then use `project make NAME --key KEY` and
`repository make --project PROJECT --forge FORGE ORG/NAME --until adopted --key KEY`.
`forge setup` offers one owned forge; repeating setup does not make another.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- A forge's key or tokens are replaced by `forge replace FORGE FILE`:
  a GitHub App's new key, or a tokens file of the same Forgejo user. A
  second connect is refused with `connected already` (exit 2).
  Another user's tokens are another forge: removed and connected
  again, a forge is new, with a new number.
- temper sets up an owned Forgejo under a box alone: elsewhere, `forge
  setup` is refused with `refused: not under the box` (exit 2).
- A Forgejo connected at a host name, not an IP address, is reached
  from the deployment's next start.
- While a forge of its own is kept, the deployment offers no
  playground (temper help playground).
- ctl opens no browser: it prints the address a person opens on the
  engine's machine.

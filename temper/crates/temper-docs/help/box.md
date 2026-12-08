# Run a local box

Kind: walk

Run a whole deployment on one machine, on loopback, from its configuration to a change landed on its own Forgejo, then stop it without losing the model's account.

## Before you start

- **Binary:** `temper-box` on `PATH`, git 2.41+. Checkout: `scripts/install.sh "$HOME/.local"`;
  builds need Rust's `wasm32-unknown-unknown` target.
- **Host actions:** `temper-host` needs compatible Node.js on the host
  as `node` for JavaScript `uses:` actions: `actions/checkout@v4`,
  `actions/upload-artifact@v3`. Put it on
  `--runner-path` at forge preparation (default
  `/usr/local/bin:/usr/bin:/bin`); restart after edits. Your shell's PATH alone is insufficient.
- **Host delivery checks:** `.temper/hooks/` tools
  inherit the box's startup `PATH` (its unit's `PATH` in a service).
  Install there before step 2. fabrig: `cargo`, rustfmt (`cargo fmt`, `rustfmt`), `python3`.
  Kit: `W/bin:/usr/local/bin:/usr/bin:/bin`.
  Unit: `PATH=/home/box/.cargo/bin:W/bin:/usr/local/bin:/usr/bin:/bin` (absolute paths
  for Cargo's bin and `W/bin`). Stop (step 8); restart the box unit after changing its environment.
  `--runner-path` at forge preparation configures the runner alone.
- **Capacity:** CI and tiers on `temper-host` share
  `--runner-capacity` at forge preparation (default and minimum 1). Slow tiers block CI and landings. Use 2
  for one single-job tier plus CI, or 3 for two such tiers plus CI.
  Count concurrent jobs in multi-job workflows and other repositories
  too (temper help tier). Stop real backends with Ctrl-C or SIGTERM;
  closing the terminal stops the box too. Wait for exit.
  The forge keeps the chosen capacity, not `temper.toml`.
  Prepared runners keep their registration and secrets in the same directories.
- **Backends:** choose before step 2, never mix. Real: account needed; fetch
  Forgejo and runner. Fake: no account; real local Forgejo; loopback fakes
  for GitHub, model, sign-in and remote Forgejo. Build `cargo build -p temper-box -p smith-fake-claude`
  (`fake-claude` beside `temper-box`), then `scripts/bundle.sh BUNDLE`.
- **Directories:** `CONFIG`, `DATA`, `CACHE`: absolute, empty, private
  (0700), no links, for this box. `DIR`: private.
- **A model account:** real: private login export, API key, browser
  sign-in, or Claude Code; sign in at step 5 or in `CONFIG`.
- `BUNDLE`: fake bundle directory.
- `REQUEST`: change request file.
- `OFFER`: number from `task show` (step 6).
- `CHANGE`: change task number (step 6).
- `FORGE`: Forgejo number (step 4).
- `NAME`: Claude Code login, 1–32 lowercase letters, digits or hyphens (step 5).

## 1. Write the configuration

```
temper-box init --box --config CONFIG --data DATA --cache CACHE
```

Init picks loopback ports 8367–8371 (clients, owned Forgejo, fake forge,
demo LLM, webhooks) or free ports, then releases them; start refuses occupied
ports. Step 2 on empty directories initializes and retains ports. For another
box, keep the first running and use empty directories. Browser cookies ignore
ports: a box trusts all loopback listeners. `--fake-backends` refuses a
plain `temper-box init` configuration (no playground).

Expect: `init: wrote DATA/worker.secret`; box command last. Default
worker: `local`, 4 places. Workers live in settings; no `worker.digest`.

**Claude Code:** init adds Anthropic's provider and endpoint beside OpenAI's.
The worker uses `claude` on its startup `PATH` or fetches its pinned build on
first use. `PROGRAMS`: `DATA/programs` (separate from your Claude configuration)
or an existing login's parent. `me` lists provider 2, Anthropic, `claude_code`;
use it in step 5. Keep the demo model within init's limits.

`temper-box init: CONFIG/temper.toml: already exists` (exit 1): use empty directories.

**Coding runs:** edit `[environment]` in `CONFIG/temper.toml` before step 2;
preserve the rest of the document. Absent: the worker's own
`HOME` and `PATH`. A table gives exactly its entries, with the worker's own
`HOME` and `PATH` added where it omits them; no other process variables.
Use deployment-specific absolute paths; no `~` or `$HOME` expansion:

```toml
[environment]
PATH = "/home/coder/.cargo/bin:/usr/local/bin:/usr/bin:/bin"
HOME = "/home/coder"
```

Install tools on this PATH: Rust's `cargo` in `.cargo/bin` and
its toolchain. Run user: usable `HOME`; exclude credentials.
Stop (step 8); restart the box (step 2).

## 2. Start the box

Real:

```
temper-box --config CONFIG --data DATA --cache CACHE
```

Fake:

```
temper-box --fake-backends --bundle BUNDLE --config CONFIG --data DATA --cache CACHE
```

`temper box` in a terminal runs the TUI in front, downloading `temper-box`
once per build if needed. It signs in and shows the link (temper help tui).
Quitting stops the box. Other lines and errors: `DATA/box/logs/box.log` beside
step logs. This walk reads the link from `temper-box` alone; keep it running.

Expect:

```text
Open this link in a browser on this machine.

http://127.0.0.1:PORT/sign-in?secret=...

It signs you in as this temper's owner, once, within 2 hours.
Opened after that, it prints a fresh one here.
In a terminal: temper http://127.0.0.1:PORT
```

On a fresh fake box the kernel picks five ports (leaving 8367–8371 free);
restart keeps them. Link alone: stdout; other lines: stderr, including fakes'
`box: effective configuration DATA/box/fake-backends/config`, `box: model key FILE`
and `box: GitHub own App id 1, key file FILE`.

If the box gives up, the link won't answer; fix the terminal's error and rerun.
Occupied port: no link. `missing or nonexecutable adapter`: build `fake-claude`
beside `temper-box`. `not in current init shape`: use empty directories.
`retained documents must be private files`: `chmod 600` the effective document.
Refusals name reason or restart, exit 1. Keep and report `DATA`. Incompatible
store: no translation. Stop, move `active`, `generations/`, `transcripts/`
together out of `DATA/deployment`, restart empty and sign in again.

## 3. Sign in

Give the box's link on stdin, never as an argument:

```
temper ctl DIR sign-in -
temper ctl DIR me
```

Expect: `party 1 · LOGIN · Owner`, LOGIN the configured person; `me` lists no project yet.

Policy 1 sizes future projects; `project-policy` immediately resizes the open
period and parties' pools (temper help configure). After setup `project show
PROJECT`; funding: temper help weekly-budget. If refused (exit 1), use the
fresh link alone after a blank terminal line.

## 4. Set up Forgejo on this machine

When `me` lists no project, leave out `--project`: setup creates a project named `hello`.

```
temper ctl DIR forge setup --org work --repository hello --key KEY
```

Expect: `setting up`, then `project: PROJECT · hello`,
`Adopted work/hello on forge FORGE as owned.` and
`It is the project's home.`

Use the printed `PROJECT` number in later commands.
Add `--project PROJECT` to choose an existing project.

`--playground` without `--project` creates `widget`:
`project: 1 · widget` on a new box.

`DATA/box/logs/box.log`:

```text
HH:MM:SSZ Forge FORGE (Forgejo): starting
HH:MM:SSZ Forge FORGE (Forgejo): started
```

The forge's hands are in `DATA/box/logs/forgejo-FORGE.log`:

```text
YYYY-MM-DDTHH:MM:SSZ Forgejo: api http://127.0.0.1:PORT/api/v1
YYYY-MM-DDTHH:MM:SSZ Forgejo: person LOGIN
```

Headers: `DATA/forge-FORGE/person_read.header`, `person_write.header`;
use `curl -H @PATH` for privacy. Repository links sign in through temper;
if unavailable (`box.log` says why), use `person_password`.

On timeout (exit 3, 300 s), `temper ctl DIR forge list --until made:FORGE`.
`temper ctl DIR forge list` names fetch/start failures.

## 5. Give the model an account

Choose one; `me` lists providers (init's OpenAI: 1).

Imported login:

```
temper ctl DIR account import FILE --key KEY
```

Browser sign-in (fake: any HTTP client):

```
temper ctl DIR account connect PROVIDER --key KEY
```

Private API key file (fake: printed model key file):

```
temper ctl DIR account add-key PROVIDER FILE --deployment --key KEY
```

Claude Code login (step 1); `ACCOUNT`: provider 2's from `account list`:

```
temper ctl DIR account declare 2 claude_code NAME --key KEY
temper-box program-login --config CONFIG --data DATA --cache CACHE NAME
temper ctl DIR account list
temper ctl DIR account verify ACCOUNT --source program
```

Use fresh NAME (even after forgetting) and KEY. `program-login` signs in at
`PROGRAMS/NAME`. For an existing login, use its parent and name; skip
`program-login`. One box at a time.

```
temper ctl DIR account list --until usable
```

Expect: `moved in: account N`, an address, `done: add-key`, or
`Program source S: NAME`, then verify's `asked`; wait ends `met`.

`key file mode 0o644 permits group or other access` (exit 1): `chmod 600 FILE`;
repeat call and key. Remote browser: provider 1's callback needs a tunnel.
Give the person its address and `ssh -L 1455:127.0.0.1:1455 HOST`, HOST this machine.
`not met: timeout` (exit 3): reopen the browser sign-in address and wait again.

## 6. Ask for a change

```
temper ctl DIR chat start --project PROJECT --as-allowed - --key KEY < REQUEST
temper ctl DIR task show TASK --until offered
temper ctl DIR task accept TASK OFFER --as-allowed --key KEY
```

Expect: `done: task TASK, chat`; `task show` prints the offer and `met`.
Use a fresh `KEY` to accept; the accept names `CHANGE`.
`chat show TASK` reads the conversation.

If not: `Hello from the local fake model.`: no offer; step 8.
If refused, read `me` and `way list --project PROJECT`.

## 7. Follow the change to its landing

```
temper ctl DIR change show CHANGE --until landed --timeout 3600
temper ctl DIR change show CHANGE
```

Starter CI passes.
The pull request printed by `change show` has its diff, CI runs and
logs; temper's review gate is read with `change show`.

Expect: `change CHANGE · work/hello on forge FORGE · `, branch and `into main`,
then `met`; `change show` names its step, `landed`, and merge commit.

`not met: timeout` (exit 3): read `change show CHANGE` and
`task show CHANGE --tree`; act, wait again.
`not met: ended`, `not met: ended: cancelled` or `not met: ended:
failed`: ended without landing. `completed, no change` means success
without a change. `temper ctl DIR task show CHANGE` prints its report.
`not met: held`: `held: task N (REASON)` names change, writer or
reviewer; `temper ctl DIR task show N` prints its way out.
`held before registration: REASON` (exit 2): no pull request yet;
`task show CHANGE` prints its way out.

### Connect a coding agent

After onboarding, keep the Box running. In another terminal, choose:

```
temper box connect claude
temper box connect codex --data DATA
```

Use its data (fake backends: `box: effective data`). Setup
installs a personal skill and signs in the first eligible **deployment owner**
(includes writes). For less authority, use manual ctl sign-in with a separate
role. Try “Use Temper to show my open work.” Use a new agent session if needed.

After restart, reissue interrupted waits. Revoke using the reported directory:

```
temper ctl DIR sign-out </dev/null
```

Rerun setup after sign-out or expiry. Slots full? Wait for the reported expiry
or end an unused sign-in. An edited, standalone or other-Box skill conflicts;
`--replace-skill` replaces this program's skill, not either sign-in.

## 8. Export the account, then stop

Real backends: export first:

```
temper ctl DIR account list
temper ctl DIR account export ACCOUNT FILE
```

`ACCOUNT`: `sign_in`, `granted`; `FILE`: absent.
Stop with `SIGINT` (Ctrl-C) or `SIGTERM`.

Expect: `moved out: account ACCOUNT to FILE`; `DATA/box/logs/box.log` ends `Stopped`.

`account export: not signed in` (exit 2): add a key. On failure keep running.
`temper ctl: the engine holds its N answers of the last day; room again
at TIME` (exit 2): nothing moved; export after TIME. `temper ctl: unsent`
(exit 1): busy, nothing moved. For these and other failures, export later.

## Clean up

- Resume with `CONFIG`, `DATA`, `CACHE`. Reset fakes: remove `DATA/box/fake-backends`.
- Keep step 8's `FILE` private until import removes it.
- Remove key files once accounts work; remove `DIR` when done.

## Next

- temper help ctl: calls, keys and exits.
- temper help github: GitHub beside Forgejo.

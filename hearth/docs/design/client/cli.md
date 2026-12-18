Contract: the `hearth` binary's command line, its printed records and its exit codes; people, scripts and CI that run `hearth render`, `diff` and `build` and read their output or status depend on it.

# The client's command line

What the `hearth` binary builds today: three commands, run in-process by any
user, over a local repository and a store of the user's own. The rest of the
client (the steward's socket, the other commands, root-only commands) is
unbuilt and listed in [`unbuilt.md`](unbuilt.md); the area's map is
[`README.md`](README.md).

## Commands

```
hearth render [<target>…] [--at <rev>] [--repo <path>] [--store <path>] [--resolve] [--json]
hearth diff <from> <to> [--target <t>]… [--repo <path>] [--store <path>] [--resolve] [--json]
hearth build <target> [--at <rev>] [--repo <path>] [--store <path>] [--json]
```

- **`render`** renders each target named, or every target of the revision,
  at a revision, and prints each target's spec: its parts with their
  digests and, for a spec with packages, its resolution's key, `needed` or
  `known` as the store holds it, with the layer keys once known. Targets
  are rendered in name order, each once, whatever order they are named in.
  With `--resolve`, it first resolves the resolutions the store lacks.
- **`diff`** renders both revisions and prints, per target, what changed
  between them: every target of either side, or those named by `--target`,
  given once per target. `<from>` and `<to>` are the two words after `diff`;
  options follow them.
- **`build`** renders the target, resolves it, plans its three layers and
  prints each layer's key and state. Its layers' steps have no runner yet:
  the first step it needs answers `unavailable`, and it exits 69.
- **Arguments:**
  - `--at` names the revision, `HEAD` by default; `diff` refuses it.
    `--target` belongs to `diff` alone; `--resolve` to `render` and `diff`.
    `build` takes exactly one target, as a word.
  - `--json` may stand anywhere among the options, and chooses the form of
    both streams, a refusal's included (a `--json` that takes a command's
    or a revision's place is refused as one, in JSON).
  - An unknown command, an unknown option, a word where none is taken, an
    option without its value, or a malformed revision is a usage refusal
    (exit 64).
- **A revision** is checked for its form only: 1 to 255 bytes of ASCII
  letters, digits, `.`, `_`, `/` and `-`, not starting with `-`. git
  resolves it to a commit; one that names no commit exits 64. A revision is
  always a commit: what is not committed is not rendered.
- **The repository** is `<path>/.git` where it exists, a directory or a
  gitfile, else `<path>`, with `<path>` from `--repo`, relative to the
  current directory. Without `--repo`, it is the `.git` of the nearest of
  the current directory and its parents that holds one. A path that does
  not exist cannot be opened (exit 75). A directory that is no git
  repository opens, and git's refusal is an error of the answer, of kind
  `tool`.
- **The store** is `--store`, relative to the current directory, else
  `$XDG_CACHE_HOME/hearth/store`, else `$HOME/.cache/hearth/store`. An empty
  or relative `XDG_CACHE_HOME` or `HOME` counts as unset; with neither, and
  no `--store`, the store cannot be opened (exit 75). The store, any parent
  it lacks, and its `cache`, `resolutions` and `staging` directories are
  made mode 0700 on first use. Two commands over one store take turns: the
  second waits for the store's lock and says so once on standard error.
- **Nothing else configures it.** It reads no configuration file, and of its
  environment only `XDG_CACHE_HOME` and `HOME`. It runs on built-in limits,
  fetches through no proxy, and runs its tools at fixed paths,
  `/usr/bin/git` and `/usr/bin/mmdebstrap`.

## Streams

- **Standard output holds only the answer:** a command's records, its
  errors among them, then its outcome.
- **Standard error holds the rest:** progress (a resolution as it starts and
  ends, the wait for the store's lock, the strays found in the store) and a
  refusal before any answer.
- **A refusal before an answer** (a usage refusal, a repository or a store
  that cannot be opened) prints nothing on standard output, one record on
  standard error, and exits 64 or 75.
- **A command's errors are part of its answer:** a target's or a
  revision's errors go to standard output, after what did render.
- **A stream that breaks** (a closed pipe) ends the command with 75, as
  does a signal that stops it.

## Two forms

Text by default, for people; JSON lines with `--json`, for scripts. Both
forms print the same records in the same order.

### JSON lines

- **Each stream starts with its version line,** then one record per line:

  ```
  {"record":"version","client":1}
  ```

  Version 1 is the current major version. Within it, records and fields are
  only added; a renamed or removed field is version 2. A reader ignores
  fields it does not know.
- **Every line is one JSON object** whose `record` names its type. Digests
  and keys are 64 lowercase hex digits; modes are four octal digits as a
  string; counts are integers. A variant is an object with its `kind`, and
  the variant's own fields under a key of the same name
  (`{"kind":"failed","failed":{"side":"to"}}`).
- **A reader does not depend on the order of keys** within an object.
- **The records:**

  | `record` | Stream | Fields |
  |---|---|---|
  | `version` | both, first | `client`: the major version |
  | `spec` | out | `target`; `commit`; `digest`, the spec's; `resolution`, for a spec with packages: `{"kind":"needed","key":…}` or `{"kind":"known","key":…,"keys":{"packages":…,"software":…,"config":…}}` |
  | `part` | out | `target`; `name`; `digest`; for `packages`, `initramfs_file` when the spec ships one; the part's value under its `name` |
  | `change` | out | `target`; `kind`: `added` (`spec_digest`), `removed`, `same`, `failed` (`side`: `from`, `to` or `both`) or `changed` (`parts`, each part's change; `rebuild`) |
  | `error` | out | `side` in a diff; `kind` and its value; `class`: `configuration` or `operational`; `at` and `also`, places (`path`, `line`, `column`); `target`; `task` |
  | `layer` | out | `layer`: `packages`, `software` or `config`; `key`; `state`: `found`, `to_build` or `built` |
  | `failed` | out | `layer`; `step`: `fetch`, `mmdebstrap`, `verify`, `place`, `software.sh`, `users`, `tree`, `tmpfiles`, `presets` or `customize.sh`; `why`: `unavailable` |
  | `outcome` | out, last | `outcome`; for `diff`, `from`, `to`, `targets`, `changed`, `unchanged`; `left_out`, the errors past the bound |
  | `resolving`, `resolved`, `unresolved` | err | `key`, the resolution's; `resolved` adds `took_ms` |
  | `waiting` | err | `store` |
  | `strays` | err | `store`; `count`; `first`, the first stray's path |
  | `startup` | err | `kind`: `usage` (`misuse`: `command`, `option`, `value` or `revision`; `word`) or `unopened` (`what`: `store` or `repository`; `path`; `error`); `outcome`: `usage` or `try_again` |

- **A spec's lines:** a `spec` line, then a `part` line named `meta`, then
  one `part` line per part of the spec, in the spec's order, an empty part
  too. A diff prints a `change` line per target, then its `outcome`; there
  is no `diff` record. A build prints a `layer` line per layer, bottom up,
  then a `failed` line if a step ended it.
- **An error's kinds:** `reserved`, `ids`, `exported`, `collision`,
  `resolution`, `store`, `evaluation`, `schema`, `repository`,
  `composition`, `tool`, `decode` and `guard`. `evaluation` carries its
  fault's name as a string; `store` carries `store` with `step`, or with
  `limit` (`resolutions`, `layers` or `cache_files`) and `most`, beside
  `kind`.
- **The values inside a part, a part's change and an error's kind** are
  render's values, under the names its vocabulary
  (`hearth-domain-render-vocabulary`) gives them, in snake case. Their
  exact forms are pinned, line for line, by the records crate's tests:
  [`pins.rs`](../../../crates/hearth-client-protocol-records/src/tests/pins.rs)
  and the files under its `pins/` for specs, parts and changes, and
  [the errors' pins](../../../crates/hearth-client-protocol-records/src/tests/errors/pins.rs)
  for each error kind, its envelope included. A change to a pinned form
  changes this contract.

### Text

- **Lines for people,** one block per record. Digests and keys are cut to
  their first 12 hex digits; modes are four octal digits; a quoted value
  escapes `"`, `\`, newline and control bytes.
- **A spec:** the meta part's lines, a `spec` line with the spec's digest,
  then a line per part (`<name>  part <digest>`, the packages line adding
  `resolution <key> needed` or `known`), each followed by the part's own
  lines, and, once the resolution is known, a `keys` line with the three
  layer keys. A blank line separates one spec from the one before.
- **A diff:** a line per target that changed (its name, then `added spec
  <digest>`, `removed`, `failed (<side>)`, or what to rebuild: `rebuild from
  packages`, `rebuild from packages, resolution needed`, `rebuild from
  software`, `rebuild from config`, `new slot only` or `nothing to build`),
  each followed by its parts' changes. Unchanged targets print nothing. It
  ends with a blank line and `<n> of <m> targets change; <k> are
  unchanged.`
- **A build:** a line per layer, `<layer>  <key>   found`, `to build` or
  `built`, then `failed  <step> <layer>   unavailable` if a step ended it.
- **Errors:** one line each, `[<side>: ][<path>:<line>:<column>: ][<target>:
  ][<task>: ]<message>[ (<also>)]`, a tool's last lines after it indented
  by two spaces; a blank line separates the first error from the records
  before it. Errors past the bound end the answer as `<n> more errors`.
- **Progress:** `resolving <key>`, `resolved <key> in <n> ms`, `resolution
  <key> failed`, `waiting for the store's lock: <store>`, `strays in the
  store <store>: <n>, the first <path>`.
- **A refusal before an answer:** `hearth: unknown command: <word>`,
  `unknown option: <word>`, `option needs a value: <word>`, `malformed
  revision: <word>`, or `cannot open the store <path>: <error>` (`the
  repository`), each after `hearth: `.
- **The exact lines** of every record are pinned by the same tests as the
  JSON lines', and end to end by the binary's tests
  ([`end_to_end.rs`](../../../crates/hearth/tests/end_to_end.rs),
  [`refusals.rs`](../../../crates/hearth/tests/refusals.rs)).

## Exit codes

| Code | Outcome | When |
|---|---|---|
| 0 | `done` | the answer asked for; a diff with no difference |
| 1 | `negative` | a diff found differences |
| 2 | `failed` | a configuration error in the revision; a record the printer refused |
| 64 | `usage` | a usage refusal; a target named that the revision lacks; a revision that names no commit |
| 69 | `unavailable` | nothing runs what was asked: a build's step with no runner |
| 75 | `try_again` | an operational failure that may pass (git, the resolution's mmdebstrap, a fetch, a timeout, a store full or broken); a repository or a store that cannot be opened; a broken stream; a signal |

- **0, 1 and 2 keep the meanings of the tools hearth replaces:** 1 is an
  answer, 2 a failure whose input must change. **64, 69 and 75 are
  `sysexits.h`'s** `EX_USAGE`, `EX_UNAVAILABLE` and `EX_TEMPFAIL`, so a
  script can tell a refusal from a failed render, and a failure that may
  pass from one that won't.
- **The worst outcome wins,** over every target and both sides of a diff,
  in this order: `usage`, then `failed`, then `try_again`, then `negative`,
  then `done`. A target `render` names that the revision lacks is
  `usage`, unless a refused `hosts/` document hides the revision's
  targets, and so is a target `diff` names that neither side has; no
  record names it, and the targets that exist still print. A diff with a failed target is `failed` or `try_again` by
  its errors, never `negative`: what it answers is incomplete.
- **`unavailable`** replaces `done` when a build's step answered
  `unavailable`; a worse outcome stays.
- **A record the printer refuses** (longer than its bound, 16 MiB, or text
  JSON cannot carry) is left out, and the answer is at least `failed`.
- **The code is the terminal outcome's,** by one total function; in JSON
  lines the `outcome` record names it.

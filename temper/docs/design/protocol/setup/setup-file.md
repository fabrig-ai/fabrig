Contract: an owned or fake forge's setup file, its place, version and members, and the once-only rule of `forge prepare`'s flags that write it; every later build that runs a kept forge reads it, and a host's own units write it through those flags.

# A forge's setup file

Where an owned or fake forge listens, and what runs it, are chosen when
the forge is set up and kept with it, never in the deployment's
document. The forge's record keeps its API's address and its remotes'
base; the setup file keeps what its processes need.

## 1. The file

- **Where:** `forge-N/setup` in the data directory for an owned Forgejo
  that temper's commands run, `playground-N/setup` for the fake forge,
  N the forge's number, beside the forge's own files
  ([forges.md](forges.md)). The directory is made 0o700 as needed, the
  file 0o600. A forge's removal removes it with the directory.
- **What it holds:** a JSON object of temper's, written by temper and
  read by temper alone, never by hand, so its members are the code's
  (`temper/crates/temper-forge-setup/src/setup_file.rs`, and the member
  forms and bounds in `temper/crates/temper-forge-setup/src/machine.rs`):

  | Member | Kind | Holds |
  |---|---|---|
  | `version` | both | `1` |
  | `kind` | both | `owned` or `fake` |
  | `listen` | both | `{ "socket": ADDR }`, a socket address on loopback |
  | `remote` | both | the remotes' base, `http://` and the address unless given |
  | `git` | fake | the git program, a path in the data directory: `demo/bin/git` |
  | `person` | owned | `{ "login", "email" }`, the person's account on the Forgejo |
  | `forgejo` | owned | `"fetched"`, temper's pinned build in the cache, or an absolute path |
  | `runner` | owned | `null` for none, or `{ "binary", "labels", "capacity", "path" }`, `binary` as `forgejo` is |
  | `public` | owned, optional | an `https` origin the Forgejo is reached at |
  | `mirror` | owned, optional | `{ "forgejo", "runner" }`, an `https` origin each, in place of fabrig.ai ([fetch.md](fetch.md)) |
  | `sign_in` | owned | the OpenID provider's client the Forgejo signs its people in through, or `null` |

  A file of another `version`, or one that doesn't read, refuses the
  command, naming the file. A file whose `kind` is not its directory's
  refuses it too. A change of its members moves its `version`, and a
  build reads the versions before its own, as a stored format's does.
- **Written once:** by the engine's routing, under the box, before it
  asks the box to start the forge's group, with a port it chose on
  loopback; or by `forge prepare N` on a host's own units (section 2).
  Nothing writes it again: a file present is never replaced, even when
  two writers race.
- **Read by every command for the forge:** `forge fetch`, `prepare`,
  `run`, `source`, `sign-in` and `remove`, and the box's group, each
  through the one reader. A forge with none refuses the command, naming
  the file and `forge prepare`'s flags.

## 2. A host's own units

A host's own units run an owned Forgejo with no box (`temper help
server`), and its forge is connected as managed. Its setup file is
written by the first `forge prepare`, from flags a person gives:

| Flag | Required | Gives |
|---|---|---|
| `--listen ADDR` | yes | `listen`, a socket address on loopback |
| `--remote URL` | no: `http://` and `--listen` | `remote` |
| `--public ORIGIN` | no: none | `public` |
| `--person LOGIN EMAIL` | yes | `person` |
| `--forgejo PATH` | no: fetched | `forgejo`, a cache path or an absolute one |
| `--runner-label LABEL`, repeated | no: no runner | `runner.labels` |
| `--runner-binary PATH` | no: fetched | `runner.binary` |
| `--runner-capacity N` | no: 1 | `runner.capacity` |
| `--runner-path PATH` | no: `/usr/local/bin:/usr/bin:/bin` | `runner.path` |
| `--sign-in CLIENT` | no: none | `sign_in`, a client of the OpenID provider |

- **Once only.** With a setup file present, `forge prepare N` with no
  flags reads it, as every other command does; with flags, each must
  equal the file's, or the command is refused, naming the first that
  differs and both values: `setup differs at <member>: the file has A,
  the flag B`, so that a second run can't change a live forge. Other
  commands take none of these flags.
- **Checked as the members are:** each flag's value is refused as its
  member's is, naming the flag.
- **No flag writes `mirror`.**

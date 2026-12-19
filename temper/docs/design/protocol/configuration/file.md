Contract: `temper.toml`, the file a person writes to run each of temper's binaries, its keys, refusals and notices, and the three directories every command takes; every deployment's operator, `temper-box init`, help's `config` pages and the `configuration` reference page depend on it.

# The file, `temper.toml`

What a person writes to run temper: a few lines of TOML, one file per
binary, read by the `toml` crate's parser through one table, which help,
the `configuration` page and `init` are rendered from. The file gives
the start a document the code builds and checks; a person never writes
that document, and `temper.json` is refused by name. Its format number
follows the rule every file a person writes follows
([`file-formats.md`](file-formats.md)).

## 1. In one page

- **One file per binary,** `temper.toml` in the configuration directory
  (section 4): `temper-box` reads a standalone file, engine and worker
  in one process; `temper-engine` an engine alone's; `temper-worker` a
  worker alone's. Each binary's table is its own, so a key of another
  shape is refused, naming its line and the binary whose key it is
  (section 3).
- **TOML, flat, named by what a person means** (section 2): `listen`,
  `public`, `workers`, `engine`, `owner`; a table only where a group
  means something of its own. Its values are plain: an address a
  string, a path a string typed by its directory.
- **Strict, naming the line:** an unknown key, a wrong type or an
  out-of-bounds value refuses the start as
  `temper.toml:LINE: KEY: WORDS`, as smith's `config.toml` does.
- **Its format** (`file-formats.md`): `format = N` in its top table,
  absent 1; this release reads format 1 alone. A newer format is
  refused by name; an older one's keys are moved to the newest as they
  are read, each said on stderr (section 5).
- **One table declares every key** (section 3), in
  `temper-config-shell`: its set (public, internal, test), its shapes,
  its form and bound, its default, a line, and the start's members it
  gives. Help (`temper-box help config`, `temper-engine help config`,
  `temper-worker help config`), the reference page `configuration` and
  `init`'s file are rendered from it (section 6).
- **A problem a start finds at a member a key gave** names that key and
  its line.
- **Code reads the file only through the table:** one crate parses
  TOML, and only it names the file.
- **`temper.json` is refused by name** (section 5), and the
  `configuration` page says where each of its members went.
- **Places are the worker's setting's:** no file has `slots`.
- **A box's file is one line,** `listen`, which `temper-box init`
  writes (section 6); an engine's and a worker's a few, written from
  help.

## 2. Its format

- **TOML 1.0, read whole at start,** at most 1 MiB, as UTF-8, by the
  `toml` crate's parser alone, `toml::de`'s spanned tables
  (`toml::de::DeTable`), the workspace's `toml` without its writer or
  its `serde` where the crate allows. Its spans give each refusal its
  line. temper parses TOML nowhere else.
- **Its values are plain.** A socket address is a string,
  `"127.0.0.1:7100"`; a path is a string, typed by its directory
  (section 4: a data path relative to the data directory or absolute);
  a list is a TOML array; a group is a table. No key takes a duration
  or a size; one that comes to follows smith's form, whole seconds with
  the unit in the key's name.
- **Refusals,** one line each on stderr, every one found, then exit 1
  before io starts:

  | What | Its line |
  |---|---|
  | TOML that doesn't parse | `temper.toml:LINE: WORDS`, the parser's message |
  | a newer format (`file-formats.md`, 5) | `temper.toml: format 2; this temper-box reads format 1: upgrade it, or write the file at format 1`, the binary's own name |
  | `format` that isn't a whole number from 1 | `temper.toml:LINE: format: a whole number from 1` |
  | an unknown key | `temper.toml:LINE: KEY: unknown; temper-box help config lists the keys`, the binary's own name |
  | another shape's key | `temper.toml:LINE: KEY: a key of temper-engine's file, not temper-worker's`, with the binaries that read it and this one |
  | a moved name (3.3) | `temper.toml:LINE: KEY: moved: WORDS` |
  | a wrong type, a bound passed, a duplicate | `temper.toml:LINE: KEY: WORDS`, saying the form or bound, as `a socket address, such as "127.0.0.1:7100"` |
  | a required key absent | `temper.toml: KEY: required in temper-engine's file` |
  | a problem the start finds at a member a key gave | `temper.toml:LINE: KEY: WORDS`, WORDS the start's own |
  | one at a member a key's default gave | `temper.toml: KEY (its default): WORDS` |

  KEY is the key's dotted path, an array's entry by its index from 0:
  `sign_in.google.client`, `sign_in.members[1].login`. A problem the
  start finds elsewhere, in a secret's file, the store or the agent's
  configuration, prints as the start prints it. A newer format, or a
  `format` refused, is refused alone: no other key is checked.
- **Notices,** one line each on stderr, for each key that a later
  format's move touched in a file at an older one (`file-formats.md`, 3
  and 4): `temper.toml:LINE: KEY: format 1; format 2 writes it as
  WORDS`; `temper.toml:LINE: KEY: ignored; RELEASE took it away`; and
  for a key moved out, `temper.toml:LINE: KEY: moved: WORDS; this start
  seeded it` or `temper.toml:LINE: KEY: ignored; moved: WORDS`. The
  command goes on.
- **It holds no secret.** A secret is a file a key names, in the data
  directory, at mode 0600.
- **It's written once:** `init` writes the box's (section 6); nothing
  temper does writes it after.
- **A key whose value equals its default** is accepted; `init` writes
  none but `listen` (section 6).

## 3. Its keys

One row each in the table. The shapes: **S** standalone (`temper-box`),
**E** engine alone (`temper-engine`), **W** worker alone
(`temper-worker`).

### 3.1 Public

Help lists these.

| Key | Shapes | Form and bound | Default | What it says |
|---|---|---|---|---|
| `format` | S E W | a whole number from 1 to the newest format the binary reads, 1 in this release | `1` | the format the file is written in (`file-formats.md`), written only above 1 |
| `listen` | S E | a socket address on loopback | `"127.0.0.1:7100"` | the clients' listener |
| `public` | S E | an origin | none: the listener's origin | the address people reach, through a proxy that holds its TLS |
| `webhooks` | S E | a socket address on loopback | `listen`'s address, its port plus 1; port 0 where `listen`'s is 0; none where `listen`'s is 65535, refused as `temper.toml: webhooks (its default): listen uses port 65535; give webhooks explicitly` | the forge's webhooks' listener |
| `owner` | S E | an address, 3 to 254 visible ASCII bytes with one `@` | the process's user's login at `localhost`, as `init` derives it | the first owner, read at the first start alone; later owners are the store's |
| `workers` | E | a socket address on loopback | none: required | the workers' listener |
| `engine` | W | a socket address on loopback | none: required | its engine's workers' listener |
| `name` | W | 1 to `link.name` bytes (32 in the stock) | the host's name, as the kernel gives it, never shortened; one past that bound refused as `temper.toml: name (its default): the host's name is N bytes, past its bound of B; give name explicitly`, N its length and B the bound | the name its worker setting has |
| `[sign_in.google]` `client`, `secret` | S E | `client` 1 to 256 visible ASCII bytes; `secret` a data path | none: no Google sign-in | Google's sign-in: its client and its secret's file |
| `[[sign_in.members]]` `address`, `login` | S E | 1 to 64 entries; with `[sign_in.google]` alone | none; required with `[sign_in.google]` | each person who may sign in with Google |
| `[[sign_in.forges]]` `forge`, `client` | S E | with `[sign_in.google]` alone | none | each Forgejo whose sign-in goes through temper, by its forge's number and its client |
| `[openid]` `key`, `addresses` | S E | `key` a data path; `addresses` a list of 1, the printed link's, and 3, Google's | `key` `"provider.key"`; `addresses` `[3]` with `[sign_in.google]`, else `[1]` | temper as an OpenID provider for Forgejo's sign-in: its signing key, and the identity providers whose subjects are given as `email` |
| `[[openid.clients]]` `id`, `secret`, `redirect` | S E | `id` 1 to 255 visible ASCII bytes, `secret` a data path or absent for a public client, `redirect` its redirect URI | none | each client of that provider |
| `[push]` `key`, `subject` | S E | the push key's data path and its subject | none: no push | the deployment's push key's file and its subject |
| `[agent_kind_marks]` | S E | a table, `NAME = MARK` | the stock map | the marks for agent kind names, read at start; a present table replaces the whole stock map |
| `[programs]` `git`, `claude` | S W | an absolute path to an executable | found on `PATH` at each start, or `claude` fetched | a program that isn't found, by its path |
| `[programs]` `directory` | S W | an absolute path | `programs` in the data directory | the agent's programs directory, which holds each program source's login at `<directory>/NAME` |
| `[programs]` `forgejo`, `runner` | S | an absolute path to an executable | fetched at the owned Forgejo's set-up | the owned Forgejo's binaries, by their paths |
| `[environment]` | S W | a table of strings, `NAME = "value"`: names unique, not empty, with no `=` or NUL; values with no NUL | the worker's own `PATH` and `HOME`, appended where absent | variables its agents' programs get, in the file's order |

- **Run confinement is not a file key.** The reader refuses the retired
  `[reach]` table, empty or not, as unknown; `init`, samples and config
  help do not offer it. Nothing from the file seeds or overrides the
  live `run-confinement` setting ([`settings-kinds.md`](settings-kinds.md)).
- **`[openid]` on a box.** Without the table, a box's start gives its
  provider as `temper-box init --box` made it: `provider.key` in the
  data directory, no client and `addresses` `[1]`, where that file is
  there, and none where it isn't. An engine alone has a provider only
  with `[openid]`.
- **`owner`'s provider** is Google's, 3, where the file has
  `[sign_in.google]`, and the printed link's, 1, otherwise. With
  Google's, it is one of `[[sign_in.members]]`, as the start checks.
- **The workers' channel** is a plaintext link's on loopback: `workers`
  and `engine` take loopback addresses alone.

### 3.2 Internal and test

Help lists neither; the `configuration` page lists both, each marked.

| Key | Set | Shapes | Form | Default | Gives |
|---|---|---|---|---|---|
| `[internal]` `bundle` | internal | S E | an absolute directory | the binary's own bundle | a client bundle of another build |
| `[test.github]` `api`, `transport`, `remote`, `web`, `git` | test | S E | `api` `"HOST:PORT"`, a socket address or a host name and port; `transport` `"plaintext"`, to a loopback socket alone, or `{ server_name = "...", trust = "..." }`, `trust` a configuration path or absent for the machine's roots; `remote`, `web` URL bases with no final slash; `git` a data path, optional | github.com's | a fake GitHub |
| `[test.google]` `issuer`, `authorization`, `token`, `keys`, `transport` | test | S E | URLs within `sign_in.url_bytes`; `transport` as `[test.github]`'s; with `[sign_in.google]` alone | Google's | a fake issuer for Google's sign-in |
| `[test.push]` `services` | test | S E | 1 to 8 origins; with `[push]` alone | Google's, Mozilla's and Apple's | fake push services |

A test that needs more than the file gives, such as other limits, takes
it as a person would: a setting, the operator's `limits-held`
([`limit-settings.md`](limit-settings.md), 3), or its world's own
construction of the typed configuration. Restriction-probe failures are
inputs to the worker world, not a `[test]` key.

### 3.3 Moved names

A key named as a member of `temper.json` that has no key of its own is
refused with words saying where it went, each at most 120 bytes:

| Key | Words after `moved: ` |
|---|---|
| `slots` | `a worker's places are its setting's; temper ctl worker places NAME N` |
| `secret` | `a worker's secret is secrets/worker.secret in the data directory` |
| `limits`, `memory_bytes` | `limits are settings; ask temper, or use temper ctl settings apply` |
| `agent` | `temper writes the agent's configuration from the engine's figures` |
| `welcome` | `the welcome is a setting; change it with temper ctl settings` |
| `machine` | `a forge's place is chosen when it's set up, and kept with the forge` |
| `demo`, `llm` | `LLM providers are settings; see them with temper ctl settings show provider` |
| `owners` | `the first owner is owner; later owners are the store's` |
| `clients`, `hosts`, `application` | `temper.toml is flat; temper-box help config lists its keys`, the binary's own name |

These names stay refused at every format: none was a key of any format
of `temper.toml`, so none is an older file's key (`file-formats.md`, 4,
step 3). A key that a format's move takes out of the file is that
move's (`file-formats.md`, 3).

- **A box's worker secret** is `worker.secret` in the data directory, as
  `temper-box init` writes it; a worker alone's is
  `secrets/worker.secret` there, whose digest its worker setting holds.

## 4. The three directories

Every command that reads the file takes three directories, by skein's
arguments' rule: a flag, else its variable, else its default.

| Directory | Flag, variable | Default | Holds | Kept |
|---|---|---|---|---|
| configuration | `--config DIR`, `TEMPER_CONFIG` | `$XDG_CONFIG_HOME/temper` | `temper.toml`, and the files its configuration paths name | as a person's own files are: copied, synced or published, so it holds no secret |
| data | `--data DIR`, `TEMPER_DATA` | `$XDG_DATA_HOME/temper` | the deployment: its store, transcripts and secrets' store, the worker's secret, each set-up forge's directory, the box's own records and logs, the programs directory | the deployment: backed up whole |
| cache | `--cache DIR`, `TEMPER_CACHE` | `$XDG_CACHE_HOME/temper` | binaries fetched again at will, such as an owned forge's Forgejo and runner | never backed up |

- **The file is `temper.toml` in the configuration directory,** always:
  no command takes a file's path.
- **Resolved once, at start,** before the file is read: each directory,
  from its flag, variable or default, is made absolute against the
  working directory, by joining names. Nothing later is resolved against
  the working directory.
- **Checked at start:** the data and cache directories, and their
  missing parents, are made private (0o700) when absent; an existing one
  must be the process's user's, private, and not reached through a link
  at its name, or the start is refused, naming it. A linked parent is
  accepted.
- **Each path's kind:** a data path is relative to the data directory or
  absolute; a configuration path to the configuration directory; a
  program's path, the bundle's and the programs directory are absolute,
  refused when relative.
- **No secret in the configuration directory:** a worker's secret, an
  owned or fake forge's handover, every set-up forge's file and the
  scripted model's key are under data.
- **Each of the cluster's processes has its own three:** no two
  processes share a data or cache directory.
- **Tests give all three,** each a directory of the test's own: no test
  resolves a default under `$HOME`.

## 5. Reading

Every command that reads the configuration reads it through the table,
at its binary's shape: `serve` of each binary; `temper-box`'s own run,
`program-login`, `upgrade`, `checkpoint`, `restore`, the fake forge's
check and the fake backends' import; `temper-engine`'s `forge`
commands that read it, `upgrade`, `checkpoint` and `restore`;
`temper-worker program-login`; and each binary's `config upgrade`
(section 6). In order:

1. **`temper.json` refused:** a `temper.json` in the configuration
   directory, whatever else is there, refuses the command:
   `temper.json: moved: the configuration is temper.toml; write it from
   temper-box help config, then remove temper.json`, the binary's own
   name. Its contents are never read.
2. **`temper.toml` absent:** `temper.toml: absent; temper-box init
   writes one` from `temper-box`, and `temper.toml: absent; write it
   from temper-engine help config` from the other two.
3. **Parsed and checked** against the binary's table (section 2): its
   format read first, a newer one refused before any key is checked,
   and at an older one each key a later format moved taken to the
   newest format, with its notice (`file-formats.md`, 4).
4. **The start's document** built from the file's values and temper's
   constants and derivations, and checked by the start, every problem it
   finds at a member a key gave printed at that key and its line.

- **A binary reads its own shape alone:** `temper-box` serves no engine
  alone's or worker alone's configuration; those are `temper-engine`'s
  and `temper-worker`'s.
- **`init`'s refusal** names `temper.toml` or `temper.json`, whichever
  the configuration directory holds.
- **Notices print** on stderr, one line each, as each command above
  reads, before it goes on. `serve`'s stderr is its log: the box keeps
  it in its serve log, and whatever runs an engine or a worker alone
  keeps theirs.

## 6. Rendered from the table

- **Help:** `temper-box help config`, `temper-engine help config` and
  `temper-worker help config` print the binary's page: the file's public
  keys for that shape, each its key, default and line, then an example
  file of that shape; then its formats: `Format 1 is the newest
  temper-box reads; a file without format is format 1.`, the newest and
  the binary's own name, and for each later format a line per move,
  `format 2: KEY: WORDS`, WORDS `renamed NEW`, `converted to NEW: WORDS`,
  `moved out: WORDS` or `gone in RELEASE` (`file-formats.md`, 3). It is
  answered from the table as `help commands` is, and needs no
  deployment.
- **The `configuration` page**
  (`temper/crates/temper-docs/help/reference/configuration.md`): every
  key of every shape and set, each marked with its shapes and set, its
  form and bound, its default and its line; then each member of
  `temper.json` and where it went: a key, by the rows' members, or 3.3's
  words; then `Formats`, help's lines of formats for every shape; then
  `The merge command`.
- **`init`** writes the rendering of a file holding `listen`, the port
  it chose, and `webhooks` only where the next port isn't free.
  `listen` is the one default `init` writes, since its port is the
  machine's choice. The box's file:

  ```toml
  # temper's configuration. `temper-box help config` says what each line does.
  # Everything else is changed by asking temper.

  listen = "127.0.0.1:7100"   # where the client connects
  ```
- **`config upgrade`:** `temper-box config upgrade`, `temper-engine
  config upgrade` and `temper-worker config upgrade`, with the
  directories' flags the binary's other commands take, read the
  configuration directory's file at the binary's shape, as section 5
  gives, print its notices on stderr and its rendering on stdout, and
  exit 0 (`file-formats.md`, 6). A refusal prints as `serve`'s does,
  exit 1. None writes a file, starts anything, or makes a directory.
  Each is a row of its binary's commands, `print temper.toml at the
  newest format`.

## 7. Upgrades

- **Formats** (`file-formats.md`, 8): every file this release reads is
  format 1, the format of every file written before it, and nothing
  this release writes names `format`. A file that names `format = 1` is
  refused as an unknown key by a build before formats.
- **`temper.json` stays refused by name,** at every release: its
  members went where 3.3 and the `configuration` page say.

Contract: what temper's binaries publish on their command lines beyond their generated reference documents (who runs each, help's words, the version line, refusals and exits); people, scripts, units and CI that run temper's binaries and read their output or exit status depend on it.

# temper's command lines: the published surface

Each binary's commands, flags and variables, with their sets, forms,
lines and notes, are its generated reference documents, rendered from
its table and checked against it byte for byte. This document doesn't
restate them. The rules every binary in the repository follows (the
three sets, the names, empty is unset, a flag over its twin, the exit
codes, the help page's parts) are
[`skein/docs/foundation/cli.md`](../../../../skein/docs/foundation/cli.md).
What follows is temper's own beyond both.

## The binaries

| Binary | Who runs it | Its reference |
|---|---|---|
| `temper` | a person: the TUI on an engine, or in front of a box | [`temper-args.md`](../../../crates/temper-client-shell/reference/temper-args.md), [`temper-env.md`](../../../crates/temper-client-shell/reference/temper-env.md) |
| `temper-box` | a person or a script on one machine: the whole product as one box | [`temper-box-args.md`](../../../crates/temper-box-shell/reference/temper-box-args.md), [`temper-box-env.md`](../../../crates/temper-box-shell/reference/temper-box-env.md) |
| `temper-engine` | a deployment's engine host | [`temper-engine-args.md`](../../../crates/temper-engine-shell/reference/temper-engine-args.md), [`temper-engine-env.md`](../../../crates/temper-engine-shell/reference/temper-engine-env.md) |
| `temper-worker` | each of a deployment's worker hosts | [`temper-worker-args.md`](../../../crates/temper-worker-shell/reference/temper-worker-args.md), [`temper-worker-env.md`](../../../crates/temper-worker-shell/reference/temper-worker-env.md) |
| `temper-agent` | a worker, for each run; never a person | [`temper-agent-args.md`](../../../crates/temper-agent-shell/reference/temper-agent-args.md), [`temper-agent-env.md`](../../../crates/temper-agent-shell/reference/temper-agent-env.md) |

The variables temper's tests, harnesses, tools and scripts read are the
test set, [`test-env.md`](../../../testing/temper-test-env/reference/test-env.md);
no binary reads them.

- A binary's public commands, flags and variables are what its help and
  its reference list as public; everything else is internal and may
  change in any change, with its readers and setters.
- A command two binaries offer is the same command in both: the same
  forms, words and exits under each binary's name.
- Every variable a binary's own code reads, and every `TEMPER_` variable
  it sets for what it runs, is in its environment document. A delegated
  program, and smith's relay and program child, read their own, as
  `SMITH_MCP_SECRET`.

## Help

- **`-h`, `--help` and `help`,** alone, print the binary's help page on
  stdout, exit 0.
- **`COMMAND -h` or `COMMAND --help`** prints that command's page, exit
  0; an internal command's page says it's internal.
- **`help` with words,** in every binary, reading no directory and no
  configuration:
  - `help pages`: the pages' index;
  - `help NAME`: the page NAME;
  - `help --search WORDS...`: the sections holding every word;
  - `help commands`: the page `commands`, the binary's own table: each
    public command, then each internal one, with its usage, line,
    arguments and notes.

  A page or a search that answers nothing exits 1, its line on stderr.
  Words `help` doesn't take, or a search's words past their bounds, are
  a refusal of `help`'s arguments, exit 2.
- **`--version`** prints `BINARY VERSION (COMMIT)` and a newline on
  stdout, exit 0: the binary's name, temper's version and the build's
  commit with its dirty mark, `unknown` where the build knows none.
  There is no `version` command.

## Refusals and exits

A refusal's lines go to stderr, and it prints nothing on stdout.

- **No command,** exit 2:
  `BINARY: no command WORDS; BINARY --help lists them`, WORDS the
  arguments up to and including the first that no command goes on
  with; with no arguments, `BINARY: no command; BINARY --help lists
  them`.
- **A command's arguments refused** (a missing or extra argument, an
  unknown flag, a flag's bad value, a path past its bound), exit 2: a
  first line `BINARY WORDS: WHY`, then one line
  `usage: BINARY WORDS FORM` for each of the command's forms.
- **A failure once the arguments are taken,** exit 1: its lines, each
  as its command's notes say.
- **A command that hands over** (a program's sign-in, the owned forge's
  program, `checkpoint --hold`'s child) exits as its program did, as its
  notes say.
- **A delegated grammar** keeps its program's arguments and exits: run
  as `git`, run as `claude`, `--mcp-relay` and `--program-child`.

### The bare forms

- **`temper [ADDRESS]`:** a first word that is no command is its
  address; one that is no address, or a second word, is a refusal of
  its arguments, exit 2, its WHY saying what is wrong with the address.
- **`temper-box`:** takes no positional argument; a first word that
  doesn't begin with `-` and is no command is no command, exit 2.
- **`temper-agent AGENT.json`:** no argument, or a first argument that
  begins with `-` and is no command, is no command, exit 2; more than
  one argument is a refusal of its arguments, exit 2. A document whose
  path is a command's word, as `help`, is named by a path holding a
  slash, `./help`.
- **`temper-engine` and `temper-worker`** have no bare form: alone, each
  is no command, exit 2.

## Why

- Scripts and units tell a refusal (2) from a failure (1) by the exit
  alone, and a person reads how to get help from the refusal's own line.
- The version line is the one place a binary's build identity is
  printed: `temper box` takes a `temper-box` only when its line names
  `temper`'s own version and commit.
- Help and the reference are rendered from the one table, so what a
  person reads and what the binary takes can't drift.

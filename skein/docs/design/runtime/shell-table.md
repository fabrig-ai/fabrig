Contract: what every binary on `skein-shell`'s table prints and reads: its settings, help, version line, refusals and reference documents. People and scripts read these words, and the checks of `../../foundation/cli.md` read the documents' headings.

# The shell kit: a binary's table

## 1. A binary's table

What `../../foundation/cli.md`, 6 to 8 asks of skein: one table per binary,
whose types and rendering every tree's binaries share. A tree's rows are
its own; the binary's crate holds them as constants. It is portable: it
takes bytes and returns text, and reads nothing. The table's types are
the code's (`skein_shell::Table`, `Command`, `Settings`, `Variable`);
this document fixes only what they print and how they read a binary's
arguments and environment.

### 1.1 Sets and settings

- **Every entry has a set:** public, internal or test
  (`../../foundation/cli.md`, 4).
- **Each setting is a flag,** `--name VALUE`, in a group of settings that
  has one line of its own, with its set, its environment twin where the
  table declares one, and its default. A table's groups are taken by
  every command; a command may add groups of its own.
- **Resolving them** takes the arguments after the command's words and
  the process's environment:
  - a flag's value is the next argument; a flag given twice, or with no
    value after it, refuses; `--` ends the flags, and it and every
    argument after it are left, with the arguments no setting takes, to
    the command;
  - the flag wins over its twin, and the twin over the default;
  - an empty variable is unset;
  - a default is a text, none (the setting is required), or a base
    directory: `$XDG_CONFIG_HOME`, `$XDG_DATA_HOME`, `$XDG_STATE_HOME`
    or `$XDG_CACHE_HOME` when it is an absolute path, else `$HOME` with
    the specification's fallback (`.config`, `.local/share`,
    `.local/state`, `.cache`) when `HOME` is absolute, then the tool's
    name.
- **A refusal names the setting:** `--name VALUE is not given, and TWIN
  is not set` for a required one (without the twin's part when it has
  none); `--name takes a value: VALUE`; `--name is given twice`; and for
  a base directory with neither, `--name VALUE is not given, TWIN is not
  set, and its default $XDG_..._HOME/TOOL needs XDG_..._HOME or HOME as
  an absolute path`.
- **The host's variables** that the kit itself reads are public: `HOME`
  and the four XDG base directories, read by a setting whose default is
  a base directory. A table that holds such a setting reads them, and its
  help and documents list them without the tree declaring them again.

### 1.2 Help

Every page is lines of at most 80 columns. A two-column line puts its
first column at column 2 and its second at column 37; a first column
of more than 33 characters, or one with no second column, takes the
line's own row, with the second column on the next. A second column,
or a one-column line, wraps at spaces to 80 columns, a two-column
line's continuation at column 37 and a one-column line's at its own
indent. A part with nothing in it is left out, and parts are separated
by one blank line.

- **The page,** for `-h`, `--help` and `help` alike:
  1. `BINARY: LINE`;
  2. `usage:`, then `  BINARY FORM` for each form of a public bare
     command, and `  BINARY COMMAND [ARGUMENT...]` when a public command
     has words;
  3. `commands:`, then each public command with words: `WORDS FORM` and
     its line, the line beside the first form only;
  4. `flags:`, then each of the table's groups of settings that has a
     public one: its public flags, `--name VALUE` joined by `, `, and
     the group's line; then `-h, --help` with `Print this.` and
     `--version` with `Print the name, version and commit.`;
  5. `environment:`, when there is any: for each group of the table's
     or of a public command's, the twins of its public settings not
     already listed, joined by `, `, with `As --a, --b and --c.`; then
     each public variable that the table or a public command reads,
     once, with its line; then, for each public setting whose default is
     a base directory, that directory's variable and `HOME`, each once;
  6. the table's last line.
- **A command's page,** for `COMMAND -h` or `--help`: an internal
  command's first line is `internal: not part of BINARY's public
  command line; it may change without notice.` Then `usage:` with its
  forms; its line; `commands:`, for a command with words, each public
  command whose words go on from its own, as the binary's page lists
  them, on an internal command's page too, never an internal or test
  one; `arguments:`; `flags:`, each setting of the table's groups and
  the command's with its line, `Default: DEFAULT.` (`Default:
  $XDG_..._HOME/TOOL.` for a base directory) or `Required.`, and
  `Environment: TWIN.` where it has one, then each switch with its
  line; `environment:`, as the page's, over the command's own entries;
  and its notes. A public command's page lists its public entries; an
  internal command's lists all of them.
- **The version line:** `BINARY VERSION (COMMIT)` and a newline, as the
  tree's build identity words the version and the commit.

### 1.3 The reference documents

Rendered for `../../foundation/cli.md`, 8, each a Markdown document whose
first line is its title and whose second paragraph says it's generated
(`Generated from BINARY's table (...): a test checks it byte for byte,
and the tree's rewrite switch rewrites it.`). Each holds `## Public`
and `## Internal`, in that order, and `## Test` after them when it has a
test entry; an entry's list leaves out an item it has nothing for.

- **`<binary>-args.md`:** `# BINARY: arguments`, each set holding the
  commands then the flags of that set, each flag once. A command's
  heading is `` ### `BINARY WORDS` `` (`` `BINARY` `` for the bare form,
  `` run as `NAME` `` for a delegated grammar), followed by a list:
  `**Set:**`, `**Forms:**`, its line, `**Arguments:**`, `**Flags:**`
  (those of its own set) and `**Notes:**`. A flag's heading is
  `` ### `--name VALUE` `` or `` ### `--name` ``, with `**Set:**`,
  `**Default:**` (or `**Required.**`), `**Twin:**`, its line and
  `**Notes:**`.
- **`<binary>-env.md`:** `# BINARY: environment`, holding the variables
  the binary reads or sets, its settings' twins and the host's variables
  its settings read among them, but those it reads that two or more of
  the tables it's rendered with read. Rendered with its own table alone,
  as every tree's are (`../../foundation/cli.md`, 8), it holds them all.
  A variable's entry is its heading, `` ### `NAME` ``, then a list whose
  first item is `- **Set:** public`, `internal` or `test`, then
  `**Reads**` or `**Sets**`, `**Form:**`, `**Absent:**` (a twin's is its
  setting's default: `default VALUE`, `default $XDG_..._HOME/TOOL` or
  `required`), `**Twin of:**` for a twin, its line and `**Notes:**`.
- **A common page,** `Table::common_document`: `# TREE: common
  environment`, the variables two or more of the given tables read, the
  host's among them, as `<binary>-env.md` holds them, with
  `**Read by:**` naming the binaries. No tree keeps one
  (`../../foundation/cli.md`, 8).
- **`test-env.md`:** `# TREE: test environment`, the tree's test table
  under `## Test` alone, as `<binary>-env.md` holds a variable.

Entries keep their table's order; a variable read by several commands
appears once. The checks read these headings and `**Set:**` items
(`../../foundation/cli.md`, 9), so their form is the contract.

### 1.4 Reaching a command

`Table::reach` answers what a binary's arguments reach, so that a
binary's dispatch, help and refusals agree (`../../foundation/cli.md`, 5
and 7). It takes the name the binary was run by, argv's first word, and
the words after it, and reads nothing else. In this order:

1. **Run as another program:** a command reached by the name the binary
   runs as, when that name is the run name's last part, after its last
   `/`, is reached with every argument, its grammar delegated:
   `--help` and `--version` are its own.
2. **The binary's page and version:** exactly `-h`, `--help` or `help`
   is the page; exactly `--version` is the version line.
3. **By its words:** the command whose words are the longest prefix of
   the arguments, the bare form's none being a prefix of any. When the
   arguments after its words are exactly `-h` or `--help`, its page;
   otherwise the command, with those arguments.
4. **None:** the refusal `BINARY: no command WORDS; BINARY --help lists
   them` and a newline, WORDS the arguments up to and including the
   first one no command's words continue with, joined by spaces, or
   `BINARY: no command; BINARY --help lists them` for no arguments. A
   binary prints it on stderr and exits 2 (`../../foundation/cli.md`, 5).

### 1.5 The table's own words

What a binary answers from its table before any command of its own
runs, `Table::front`: its page, its version line, a command's page and
the refusal of a command it doesn't have (`../../foundation/cli.md`, 5
and 7). One code answers them for every binary that takes it, so their
words and exit codes are the same everywhere: a page or a line printed
goes to stdout and exits 0; a refusal goes to stderr and exits 2. It
reads the arguments after the binary's name and answers the first of
these that holds:

1. the first argument is `-h` or `--help`: the page (1.2), whatever
   follows;
2. the first argument is `--version`: the version line, whatever
   follows;
3. the only argument is `help` and no command is reached by the words
   `help`: the page;
4. the words of some command reached by one or more words are a prefix
   of the arguments: the command with the longest such words. When the
   argument right after its words is `-h` or `--help`, its page,
   whatever follows; otherwise that command runs with the arguments
   after its words;
5. the table has a bare command, reached by no words: it runs with
   every argument, or with none when there is none. For a bare command,
   `-h` and `--help` are the page's (1), so its own page is printed only
   within a refusal (below);
6. otherwise the refusal `BINARY: no command WORD; BINARY --help says
   more` and a newline, `WORD` the first argument as UTF-8 with each
   invalid sequence replaced, or `BINARY: no command; BINARY --help says
   more` and a newline when there is no argument.

A command that refuses its own arguments says `BINARY WORDS: WHAT` and a
newline, then its `usage:` part, on stderr, and exits 2.

# The tools

## 1. One table

- **A tool is a record of the table:** its name; a line saying what it
  does; its arguments, each a name, a type (a number, an amount, a word from a set,
  a text, a file, a duration) with its bound where it has one, whether
  it is required, and a line; its result, a typed record, and a line
  saying what it prints; whether it is keyed (`requests.md`, section 1); its
  reach (below); its area
  (`areas.md`); and its notes, at most 1,024 bytes, what this tool alone does
  beyond its line: a file's life, a refusal's words and what mends it,
  a step that follows.
- **Its reach,** how far a call of it goes, is one of three, and every
  row names it, so that a row without one does not compile; a row made
  from another's names its own too:
  - *read:* sends reads and watches alone and writes no file, a wait
    among them; `help`, `pending` and `settings upgrade`, which send
    nothing, are reads;
  - *act:* sends one keyed act and nothing else of its own; it is keyed,
    optionally or always;
  - *shell:* the shell's alone, never served to a program over MCP and
    never offered in its results. A shell row says too whether ctl takes
    DIRECTORY's lock for it (`command-line.md`, 1.3).

  A keyed row is an act, or the shell's with the lock.
- **A content argument** takes a file or `-` in argv, and the file's words
  inline in `--call` and MCP (`command-line.md`, 1.1; `mcp.md`, 4).
  `items`, `instructions` and `spec` take up to `tools.ask_bytes`;
  `body` takes up to 4,096 bytes. Content does not make a row the shell's.
- **A path argument** names a local file or directory, whether a `FILE`
  such as `account import`'s or a literal path such as `task message`'s
  `--file`, `task file`'s `--out`, and the copy commands' `--into`. A row
  is the shell's if every form requires a path. An optional path does
  not confer shell reach on the row; MCP refuses it when supplied,
  and refuses `-` for stdin, before running the call (`mcp.md`, 4).
- **The shell's rows** are:
  - `sign-in`, `sign-out` and `link`;
  - every row that requires a path in every form;
  - every row that writes a local file: `charter copy`, `way copy`,
    `task file` and `account export`;
  - every authorization flow, whose input or output carries an address
    to open in a browser or a code it shows: `account connect`, `forge
    connect`, `forge install`, `forge link-client`, `forge link`, and any
    row like them;
  - every row that reads a credential: `account import`, `account add-key`,
    `account replace-key`, `forge connect`, `forge replace` and `push add`,
    even if a future form takes the credential inline;
  - every row that answers a credential: `party make` and `party
    reissue`;
  - every row that sends a request changing things with no key, which
    is neither a read nor a keyed act: `chat attend`, `worker pause`,
    `worker drain`, `worker resume`, and `forge link-client` and `forge
    link` besides.

  The model a program runs would otherwise hold a file the person did
  not hand it, an address or a code that signs someone in, or a
  credential, in its context and in whatever its program logs.
- **Checked:** a step test that every row has a reach, that the shell's
  rows stay the shell's, and that a keyed row is an act or the shell's with the lock
  and an act is keyed, and that ctl's class of each row's call takes the
  lock where its reach says (`command-line.md`, 1.3); and the CLI's
  scripted machine world (`testing.md`, 4) running every read row's
  example by `--call` against its fake engine, which receives no act and
  no ask, with no file written and no lock taken.
- **Everything else is derived from it:** the parser and `temper ctl
  help [GROUP [VERB]]`, the JSON of arguments and results, and the tool
  names the pages may use (`testing.md`, 5). A test checks that each derivation
  names every tool. Its lines and notes are documentation, in the voice
  of `../../protocol/documentation.md`, section 2.3.
- **A call is a value:** a tool's name and its arguments, decoded from
  argv or from JSON and checked against the table before anything is
  sent. The runner takes a call and gives back its result; the host
  interprets neither.
- **A tool's name is its words:** a group, one of the map's nouns
  (`task`, `chat`, `work`, `goal`, `change`,
  `proposal`, `settings`, `revision`, `account`, `model`, `forge`,
  `repository`, `playground`, `hold`, `landing`, `finding`, `qa`,
  `role`, `need`, and
  area 3's `project`, `party`, `deployment` and `worker` (`workers.md`); `../../protocol/documentation.md`,
  2.4), then a verb of the closed vocabulary, `task show`; or
  one of the seven names of the client and the party, `me`, `inbox`,
  `sign-in`, `sign-out`, `link`, `pending` and `help`. A read of a part of the
  group's noun is the part's name: `task tree`, `task run`, `task
  activity`, `task turn`, `forge repositories`, `repository receipts`,
  `qa marks`, `qa passes`. `help GROUP` lists a
  group's rows; `--call`'s `tool` is the name's words, one space
  between (`command-line.md`, 1.1).
- **The table's vocabulary of placeholders** shows the arguments in
  the usage; written pages use `../../protocol/documentation.md`, 2.1.
  The table's `shown` names are `TASK`,
  `PROJECT`, `FORGE`, `INSTALLATION`, `ACCOUNT`, `PROVIDER`, `ADAPTER`,
  `SOURCE`, `POSITION`, `NAME` (a program source's), `VALUE` (a role
  grant's value, `../../protocol/way-reader.md`, 1.2), `HOLD` (a placed
  hold's number), `LANDING`, `FINDING`, `REVISION` (a
  settings revision), `REV` (a revision a read printed of the object
  acted on: a spec's, a hold's, a person task's), `PROPOSAL`, `QUESTION`,
  `CHOICE` (a person contract's code), `STATE` (its approval state), `NUMBER` (a
  setting's), `TEMPLATE`, `CHARTER`, `CURSOR`, `COUNT`, `PART`, `OFFSET`, `PAGE`,
  `TURN`, `DIGEST`, `CONDITION`, `DURATION`, `TIME`, `PERIOD` (a
  cadence's period, shown `TIME/PERIOD`, `areas-goals.md`, 1), `PRIORITY`,
  `MODEL`, `EFFORT`, `AMOUNT`, `OWNER`, `ORG`, `REPOSITORY`, `BRANCH`,
  `PREFIX`, `GATE`, `LABEL`, `IDS`, `APP`, `ROLE`, `TOPIC` (a forge topic
  a role hears, a role file's `hears`, `../../domain/forge/topics.md`, 1.4),
  `FILE`, `TEXT`,
  `REASON`, `KEY`, `AREA` (an area's name, `../../domain/areas.md`, section
  2), `PARTY` (a party's number), and `WORKER`, `PLACES` and `SHA256` (`workers.md`, 1). FINDING is written `P/N`, its
  project's number or name, then its number in the project. A step test refuses any other `shown` name.
- **Projects by name or number;** a name is resolved through `me`. A
  name is never decimal digits alone, and no two projects share one
  (jig's `domain/model.md`, 6.1), so an argument is a number or a name,
  never both, and names one project.
- **Templates, charters and policies by name or number,** the same
  way: wherever a call takes a TEMPLATE, a CHARTER or a policy's or
  such a setting's NUMBER (`--template`, `--charter`, `settings show
  charter|template|policy|charter-words|template-goal`), it takes the
  item's name too (jig's `domain/engine/settings.md`, 1, Names), never
  decimal digits alone. A template's name is resolved through the
  project's templates in `me`, a charter's through `me`'s `charters`,
  and, for `settings show`, each through the settings' inventory; the
  request sends the number. A name nothing has is usage, exit 1,
  nothing sent, naming it and where names are listed: `temper ctl:
  no template is named lean-goal; temper ctl settings show lists them`.
  Where a call prints a template, a charter or a policy by number, in
  `settings show`'s inventory and `me`, it prints its name beside it.

## 5. Open questions

None.

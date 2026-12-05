# A project's address is its name

Draft, 2026-12-05, from a chat with the user (task 34652). A project's
pages are at `/projects/<n>/…`, its number in decimal
(`../client/web/addresses.md`, 1): dev.fabrig.ai's fabrig is at
`/projects/2`. This draft puts them at the project's name,
`/fabrig`, `/fabrig/work`, `/fabrig/tasks/12`. A name then has to fit
in a path, so jig's shape of a project's name narrows to one an
address carries as it is (2), with the words temper's own addresses
use kept from names (3) and the names temper makes brought into the
shape (4). The address codec reads and prints the name (5); names
already stored keep working (6).

## 1. In one page

- **Names that fit an address** (2): ASCII letters, digits, `-`, `_`
  and `.`, beginning and ending with a letter or a digit, never digits
  alone, within a cap. No blanks, no `/`, `?`, `#` or `%`. jig refuses
  any other at make, rename and seed, as it refuses a name out of shape
  today.
- **temper's words are no project's** (3): `home`, `needs`, `chats`,
  `jig` and the rest of the first segments temper's client and server
  use are refused as names, so `/home` is always All projects' Home.
- **Names temper makes fit** (4): "My project" becomes "my-project",
  "Project N" becomes "project-N", a name taken from a repository drops
  what can't stand at its ends.
- **The name is the address** (5): `/<name>/<page>` for every page now
  under `/projects/<n>/<page>`; `/projects/<n>/…` still opens and is
  replaced with the name's address. The name is resolved from `me`,
  which every page already waits for, comparing as jig compares names,
  so `/Fabrig` opens fabrig and shows `/fabrig`.
- **Names already stored stay** (6): a stored name out of the new
  shape, or one of temper's words, keeps loading and keeps its number's
  address until it is renamed.
- **Unchanged:** a project's number, which every request and the store
  still name it by; `/chats/<task>` and `/tasks/<task>`; the inbox's
  `?project=<n>`; the public pages under `/public/projects/`
  (`../client/web/public.md`); the server's routes
  (`../client/web/serving.md`, 1), which already answer any other `GET`
  with the page.

## 2. Names that fit an address

jig's shape of a project's name (jig's `domain/model.md`, 6.1) is UTF-8
of 1 to 64 bytes, no control character, no white space at either end,
never digits alone. A name like "Project 2", "a/b" or "café" then needs
percent-encoding in a path, or can't be one segment at all. The shape
becomes:

- **Its characters:** ASCII letters, digits, `-`, `_` and `.`, the
  characters forge repositories' names use, so that a name taken from a
  repository fits as it is.
- **Its ends:** a letter or a digit at each, so that no name is `.`,
  `..`, `-x` or `x.`.
- **Never digits alone,** as now, so that a name is never mistaken for
  a number, in `/projects/<n>` among other places.
- **A cap** of 32 bytes, short enough for the rail's switcher and an
  address bar (open, 8.2). Every character being ASCII, bytes and
  characters are the same count. The bound a stored or sent name is
  read within stays 64 bytes, for the names stored before (6).
- **The same name** stays jig's: equal under simple case folding, so
  `Fabrig` and `fabrig` are one name and one address.

jig judges it where it judges the shape now: `MakeProject`, `Rename`
(jig's `domain/people/acts.md`, 1) and a seed's names (jig's
`protocol/configuration-engine.md`). A name breaking it is refused as
`NotWellFormed`, by a rule of its own: `jig_domain_people::NameRule`
gains a variant for a character outside the set or at an end, appended
in the people store's and the client wire's schemas, a change a layout
plan converts (skein's `data/codec/README.md`, 3). Its words, in jig's
client words and in temper's ctl rendering of a rule, name the
characters allowed: "Use letters, digits, '-', '_' or '.', beginning
and ending with a letter or a digit".

A name given for a seed with none becomes "project-N", N its number,
in place of "Project N".

## 3. temper's words are no project's

A name equal to a first segment temper's addresses already hold would
hide that page or route, or be hidden by it:

- **The client's pages:** `needs`, `home`, `chats`, `tasks`, `accounts`,
  `forges`, `deployment`, `welcome`, `terminal`, `told`, `remembered`,
  `oauth`, `projects` and `public` (`../client/web/addresses.md`, 1).
- **The server's routes:** `jig`, `bundle`, `robots.txt`, `sw.js`,
  `manifest.webmanifest` and `sign-in` (`../client/web/serving.md`, 1).

A name equal to one of them, as jig compares names, is refused at
make, rename and seed; how jig learns them is open (8.1). A page added
later at a new first segment adds its word: a project already holding
it keeps its number's address (5.2), and the change says so.

## 4. Names temper makes

- **The welcome's offered name,** "My project"
  (`../client/pages/welcome.md`, 1), becomes "my-project".
- **A name from a repository,** "Hello" for `work/hello`
  (`first-run-projects.md`, 1), drops the characters that can't stand
  at its ends and is cut to the cap, then its own ends again: `.github`
  offers "github". A repository whose name leaves nothing offers
  "my-project".
- **The playground's "Demo"** and ctl's `widget`
  (`../protocol/setup/owned-repositories.md`) fit already.
- **The rename and new-project fields** (`../client/view-navigation.md`)
  send what the person typed; jig's refusal, under the field, says what
  fits.

## 5. A project's address

### 5.1 Reading a path

- **The fixed first segments** read as today
  (`../client/web/addresses.md`, 1), and so does `/projects/<n>/…`, so
  that a link from before keeps working.
- **Any other first segment in the shape** (2) is a name, its tail read
  as the tail after `/projects/<n>` is: `/fabrig` Home,
  `/fabrig/work` Work, `/fabrig/tasks/12` the task on Tasks,
  `/fabrig/settings/roles/3` the role. A segment out of the shape, or a
  tail no page has, is a path that is no page, as today.
- **A name waits for `me`,** as the root does: the main is empty and
  busy while `me` is read (`../client/view.md`, 1), then the name is
  looked up in `me`'s projects, as jig compares names. Found, the page
  opens at that project's number. Not found, the person not in it or no
  project of that name, it is a path that is no page: Home, as the
  root opens it, the address replaced.
- **Then the address is replaced** with the printed one (5.2), as a
  path that prints otherwise is today: `/projects/2/work` and
  `/Fabrig/work` show `/fabrig/work`.

### 5.2 Printing an address

- **A project's pages print at its name,** spelled as `me` holds it:
  `/fabrig`, `/fabrig/work`, `/fabrig/waits?kind=…`, every page now
  under `/projects/<n>`.
- **Its number's address,** `/projects/<n>/…`, where the name isn't
  one: a stored name out of the shape or one of temper's words (6), or
  a project `me` doesn't list.
- **Printing reads `me`'s names:** the browser's address, its links'
  hrefs and the terminal client's link to the browser
  (`../client/tui/box-web.md`) print from the same `me` the pages draw
  from. A rename reaches the address as `me` brings the new name: the
  open page's address is replaced, and a link to the old name opens
  Home (8.3).

### 5.3 The codec stays step code

The codec reads a path into a place without reading anything else
(`../client/web/addresses.md`, 1): a name is a place of its own,
holding the name and the page's tail, which the domain resolves once
`me` is read, as it resolves the root. Printing takes the person's
projects' numbers and names beside the address.

## 6. Names already stored

jig checks a name's shape at make, rename and seed, and only its
uniqueness when the store is read. A name stored before, "Project 1",
"My project" or one of temper's words, keeps loading, showing and
answering as now; it prints its number's address (5.2) until an owner
renames it into the shape. No store job renames a project
(open, 8.4).

## 7. Parts and how to check them

1. **jig's shape** (2, 3): `jig/crates/jig-domain-people/src/names.rs`'s
   `name_rule`, the new rules, the seed's given name in
   `jig/crates/jig-protocol-config/src/projects.rs`, and the reserved
   words' mechanism. Checked by `name_rule`'s table (blank, `/`,
   non-ASCII, `.x`, `x-`, 33 bytes, `Home`, `abc`, `a.b-c_d` in shape),
   the seed's names tests (`jig-protocol-config`'s `project_names`), the
   core's make and rename refusals, the schemas' drift tests and the
   refusal words' goldens.
2. **Names temper makes** (4): the welcome's offered name and the name
   from a repository, checked in `temper-client-domain-pages`'s
   welcome tests.
3. **The codec** (5.1, 5.2):
   `temper/crates/temper-client-domain-forge/src/address.rs`, checked
   by its table in `src/tests/address.rs`: every page under a name both
   ways, a name in any case, `/projects/<n>/…` read, a name out of the
   shape and one of temper's words printing by number.
4. **Resolution and the shells** (5.1, 5.3): the place that waits for
   `me` in `temper-client-domain`'s route, the browser host's replaced
   address (`temper-client-shell-web`'s host tests: `/Fabrig/work`
   opens Work and shows `/fabrig/work`; an unknown name opens Home), the
   terminal client's browser link.
5. **The design:** `../client/web/addresses.md`, 1 (its table, its
   `<project>`, "It reads numbers, not the person's projects"), jig's
   `domain/model.md`, 6.1 and `protocol/configuration-engine.md`.
6. **The other tiers:** browser stories and journeys' walks that name
   `/projects/<n>` are edited as tests are, compiled, and run after
   landing (`AGENTS.md`, 5); the journeys' pages are their writer's
   (`AGENTS.md`, 4).

## 8. Open questions

### 8.1 How jig learns temper's words

jig names no temper word, so the words of 3 reach it from the
application, or aren't refused. Recommended: the application gives the
engine its reserved names at start, beside its own kinds (jig's
`domain/model.md`, 13), and jig refuses a name equal to one, as a rule
`Reserved` of its own; jig's own clients reserve none. Otherwise: no
refusal, temper's words keep their number's address (5.2), and a
project named "Home" never gets `/home`.

### 8.2 The cap

Recommended: 32 bytes, for the rail and the address bar. Otherwise
jig's 64 as now.

### 8.3 A rename's old address

Recommended: a link to the old name opens Home (5.1), and the store
keeps no former names. Otherwise jig keeps each project's former
names, and an old name, while no other project takes it, opens the
project and is replaced with its name.

### 8.4 Names stored out of the shape

Recommended: they stay and print by number (6). Otherwise their
owners are asked to rename them, on Needs you.

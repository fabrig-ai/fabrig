# A project's address is its name

Draft, 2026-12-05, from a chat with the user (task 34652). A project's
pages are at `/projects/<n>/…`, its number in decimal
(`../client/web/addresses.md`, 1): dev.fabrig.ai's fabrig is at
`/projects/2`. This draft puts them at the project's name,
`/fabrig`, `/fabrig/work`, `/fabrig/tasks/12`. A name then has to fit
in a path, so jig's shape of a project's name narrows to one an
address carries as it is (2), the words temper's own addresses use are
kept from names (3), and the names temper makes come in the shape (4).
The address codec reads and prints the name (5). The change moves at
once, at a redeploy, with nothing kept for the old form (6).

## 1. In one page

- **Names that fit an address** (2): ASCII letters, digits, `-`, `_`
  and `.`, beginning and ending with a letter or a digit, never digits
  alone, at most 32 bytes. No blanks, no `/`, `?`, `#` or `%`. jig
  refuses any other at make, rename and seed, as it refuses a name out
  of shape today.
- **temper's words are no project's** (3): the application gives jig
  the first segments temper's client and server use, `home`, `needs`,
  `chats`, `jig` and the rest, and jig refuses them as names, so
  `/home` is always All projects' Home.
- **Names temper makes fit** (4): "My project" becomes "my-project",
  "Project N" becomes "project-N", a name taken from a repository drops
  what can't stand at its ends.
- **The name is the address** (5): `/<name>/<page>` for every page now
  under `/projects/<n>/<page>`. The name is resolved from `me`, which
  every page already waits for, comparing as jig compares names, so
  `/Fabrig` opens fabrig and shows `/fabrig`. A name the person has no
  project of, an old name after a rename and `/projects/<n>/…` are
  paths that are no page.
- **At once** (6): dev.fabrig.ai holds one project, `fabrig`, already
  in the shape; nothing reads the old form or converts a store.
- **Unchanged:** a project's number, which every request and the store
  still name it by; `/chats/<task>` and `/tasks/<task>`; the inbox's
  `?project=<n>`; the public pages under `/public/projects/`
  (`../client/web/public.md`); what a path that is no page opens
  (`../client/web/addresses.md`, 1); the server's routes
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
  a number.
- **At most 32 bytes,** short enough for the rail's switcher and an
  address bar (the user, 2026-12-05). Every character being ASCII,
  bytes and characters are the same count. jig's
  `jig_domain_people::NAME_BYTES` becomes 32, and the bounds derived
  from it follow.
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
  `oauth` and `public` (`../client/web/addresses.md`, 1).
- **The server's routes:** `jig`, `bundle`, `robots.txt`, `sw.js`,
  `manifest.webmanifest` and `sign-in` (`../client/web/serving.md`, 1).

jig names no temper word, so the application gives them (the user,
2026-12-05):

- **Reserved names are the application's,** given to the engine at its
  start, beside its own kinds (jig's `domain/model.md`, 13), fixed in
  its binary. jig's own clients reserve none.
- **jig refuses a reserved name** at make, rename and seed, as jig
  compares names, so `Home` is refused as `home` is: `NotWellFormed`
  by a rule of its own, `Reserved`, appended as 2's. A seed holding one
  refuses the start, as a seed's name out of shape does. Its words: "temper's
  addresses use that name".
- **A page added later at a new first segment** adds its word to the
  list. A project already holding it is renamed before the release that
  adds it, and the change says so.

## 4. Names temper makes

- **The welcome's offered name,** "My project"
  (`../client/pages/welcome.md`, 1), becomes "my-project".
- **A name from a repository,** "Hello" for `work/hello`
  (`first-run-projects.md`, 1), drops the characters that can't stand
  at its ends and is cut to 32 bytes, then its own ends again: `.github`
  offers "github". A repository whose name leaves nothing, or a
  reserved word, offers "my-project".
- **The playground's "Demo"** and ctl's `widget`
  (`../protocol/setup/owned-repositories.md`) fit already.
- **The rename and new-project fields** (`../client/view-navigation.md`)
  send what the person typed; jig's refusal, under the field, says what
  fits.

## 5. A project's address

### 5.1 Reading a path

- **The fixed first segments** read as today
  (`../client/web/addresses.md`, 1). `projects` is no longer one:
  `/projects/<n>/…` is a path that is no page.
- **Any other first segment in the shape** (2) is a name, its tail read
  as the tail after `/projects/<n>` is today: `/fabrig` Home,
  `/fabrig/work` Work, `/fabrig/tasks/12` the task on Tasks,
  `/fabrig/settings/roles/3` the role. A segment out of the shape, or a
  tail no page has, is a path that is no page.
- **A name waits for `me`,** as the root does: the main is empty and
  busy while `me` is read (`../client/view.md`, 1), then the name is
  looked up in `me`'s projects, as jig compares names. Found, the page
  opens at that project's number, and the address is replaced with the
  printed one where it differs: `/Fabrig/work` shows `/fabrig/work`.
  Not found, the person in no project of that name, or a name a rename
  left, it is a path that is no page (the user, 2026-12-05).

### 5.2 Printing an address

- **A project's pages print at its name,** spelled as `me` holds it:
  `/fabrig`, `/fabrig/work`, `/fabrig/waits?kind=…`, every page now
  under `/projects/<n>`.
- **Printing reads `me`'s names:** the browser's address, its links'
  hrefs and the terminal client's link to the browser
  (`../client/tui/box-web.md`) print from the same `me` the pages draw
  from.
- **A project's page is shown only for a project `me` lists,** as the
  pages already choose one (`choose_project` in
  `temper/crates/temper-client-domain-pages/src/pages.rs`). A project
  that leaves `me` while its page is open, deleted or the person
  removed, leaves its page as a path that is no page does.
- **A rename** reaches the address as `me` brings the new name: the
  open page's address is replaced with the new one.

### 5.3 The codec stays step code

The codec reads a path into a place without reading anything else
(`../client/web/addresses.md`, 1): a name is a place of its own,
holding the name and the page's tail, which the domain resolves once
`me` is read, as it resolves the root. Printing takes the person's
projects' numbers and names beside the address.

## 6. At once

dev.fabrig.ai, the one deployment, holds one project, `fabrig`, in the
shape (the user, 2026-12-05). The change moves at its redeploy, with
nothing for the old form: no store job, no check of stored names, no
reading of `/projects/<n>`, no printing by number. A seed's given name
is made at a first start alone.

## 7. Parts and how to check them

1. **jig's shape and reserved names** (2, 3):
   `jig/crates/jig-domain-people/src/names.rs`'s `name_rule` and
   `NAME_BYTES`, the two rules, the seed's given name in
   `jig/crates/jig-protocol-config/src/projects.rs`, and the
   application's reserved names. Checked by `name_rule`'s table (a
   blank, `/`, non-ASCII, `.x`, `x-`, 33 bytes refused; `a.b-c_d` and
   32 bytes in shape), a reserved name refused in either case, the
   seed's names tests (`jig-protocol-config`'s `project_names`), the
   core's make and rename refusals, the schemas' drift tests and the
   refusal words' goldens.
2. **temper's reserved names and the names it makes** (3, 4): the list
   temper gives, and the welcome's offered name and the name from a
   repository, checked in `temper-client-domain-pages`'s welcome tests.
3. **The codec** (5.1, 5.2):
   `temper/crates/temper-client-domain-forge/src/address.rs`, checked
   by its table in `src/tests/address.rs`: every page under a name both
   ways, a name in any case read, `/projects/<n>/…` and a segment out
   of the shape read as no page.
4. **Resolution and the shells** (5.1, 5.2, 5.3): the place that waits
   for `me` in `temper-client-domain`'s route, the browser host's
   replaced address (`temper-client-shell-web`'s host tests:
   `/Fabrig/work` opens Work and shows `/fabrig/work`; an unknown name
   and a renamed project's old name open what a path that is no page
   opens), the terminal client's browser link.
5. **The design:** `../client/web/addresses.md`, 1 (its table, its
   `<project>`, "It reads numbers, not the person's projects"), jig's
   `domain/model.md`, 6.1 and `protocol/configuration-engine.md`.
6. **The other tiers:** browser stories and journeys' walks that name
   `/projects/<n>` are edited as tests are, compiled, and run after
   landing (`AGENTS.md`, 5); the journeys' pages are their writer's
   (`AGENTS.md`, 4).

## 8. Open questions

None.

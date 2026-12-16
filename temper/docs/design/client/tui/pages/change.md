# A change's page

Provisional, 2026-12-15, from Free Ekanayaka's request of 2026-12-14,
item 7: the terminal's page of one change, the facts the web's task page
draws of a change (`../../pages/task.md`, 3), from the same panel
(`../../forge/served.md`, 2), so that a change with no pull request
(`../../../domain/forge/change/direct.md`, 7) is seen whole in the
terminal: its changes, its finish hook's result and its landing. The
TUI had no page of a task before it. Every frame below is illustrative:
its words and look are refined on the recording
(`../../../draft/tui.md`, section 5).

## 1. Opening it

- **From a chat:** on a chat whose copy has a change (`copy.md`, 5,
  *The chat's own change*), `/change` opens that change's page; it is
  offered there alone, as a command is offered only where it changes
  what the screen shows (`README.md`, 2, *Offered*).
- **From Needs you:** a need's prompt that names a change task (its
  hold, a question its change relays, an approval asked in temper)
  offers `Open the change` among its options (`launchpad.md`, 6).
- **By its number:** `/change N` opens change N's page, from any screen
  with a project, where N is a change task of the root's project; any
  other number is said in the quiet line, `T N is no change of this
  project`, and opens nothing.
- **Esc** returns to the screen it was opened from, as it was.

## 2. What it draws

From the change's panel, watched while the page is open, as the web's
task page watches it, and redrawn at each delivery:

```
change T15 · acme/app · temper/12/c15 into temper/12/g12
Retry a short io_uring read once
landed · into temper/12/g12 as 0123456 · 12 min ago

  no pull request · lands straight into its branch
  finish hook passed at 89abcde
  gates: review ✓ at 89abcde

  3 files changed · https://forge.example/acme/app/compare/1a2b3c4...89abcde
    src/io/read.rs
    src/io/retry.rs
    tests/io/short_read.rs
```

- **Its heading:** its task, its repository by owner and name, its branch
  and its landing branch; its title; then its step in the words the web's
  page gives it (`../../forge/README.md`, 2.1), its hold or its wait in
  their place.
- **Its pull request** where it has one: its number and its address on
  the forge, `pull request #7 · ADDRESS`. A direct change says `no pull
  request · lands straight into its branch` instead, and draws no link
  to one.
- **Its checks:** its head's, as the panel carries them
  (`../../../domain/forge/change/direct.md`, 7): `finish hook passed at
  HEAD`, `no finish hook at HEAD`, or `no finish ran at HEAD`, HEAD at 7
  digits; with a pull request, its CI at the head as
  the web says it, `CI not required` among them.
- **Its gates and approvals:** each with its verdict and the head it was
  given at, as the web's page lists them, and who signed.
- **Its changes:** for a direct change, how many files changed, the
  forge's address of the comparison of its base and its head, then each
  file's path, as many as the panel names and the page's height holds,
  `and N more` past them; `files not read yet` while the panel names
  none, the address standing alone. A change with a pull request names
  its pull request's address, where the forge shows its files.
- **Its landing:** once landed, the branch it landed into and its commit
  at 7 digits, as the web's page names them (the panel carries no time
  of landing); then its tiers as the web's
  page says them while it verifies, is red or is cleared.
- **Long text** is cut at the row's end with `…`, as a list's rows are
  (`launchpad.md`, 5); the page scrolls with the conversation's keys
  (`keys.md`).

## 3. Its reads

- **The change's panel,** the subject `change` the client watches for
  the web's page (`../../forge/served.md`, 2), opened as the page opens
  and closed as it closes; nothing of the TUI's own is read or stored.
- **Before the panel answers,** the page says what it waits on as a
  screen's reads do (`loading.md`).

## 4. Open questions

- **Acts on the page** (release, cancel, amending its gates), the web's
  (`../../forge/README.md`, 2.3). Default: none; the page offers `/web`,
  which opens the change's web page, where they are.

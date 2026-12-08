# A chat's files on its page

Provisional, 2026-12-06, from `../../../draft/chat-files.md`, 7 (its F3,
section 10), on the engine's part (`../../../domain/copies/files.md`). A
chat in its own copy (`README.md`, 1, *A chat in its own copy*) takes
files its person gives the composer and sends them, then the words, and
offers each file the chat handed for download. The client's state for
both is one, the root's, shared by the browser and the terminal; what
each draws is its own. This document is that state and the browser's
part; the terminal's draws on the same state. The protocol's rules,
its bounds, the name's check, a send's steps and their readings, and a
download's pieces, are `../../forge/files.md`, shared with `temper
ctl`.

## 1. In one page

- **Given** (2.1): files reach the composer from the person, through
  the root's `Files`, each read whole or refused within the composer's
  bound, never cut; one of a name already attached replaces it.
- **Sent** (2.2) at Send, the files first, one at a time, a start and
  its pieces, each keyed, then the words once every file is admitted;
  a refusal stops the send, keeping the words and the files not sent.
- **Never reached** (2.3): the files the chat's copy still held waiting
  as the page saw it close.
- **Downloaded** (3): a handed file read in pieces, its SHA-256
  checked, then handed to the host as the root's `Save`.
- **The browser** (4): Attach asks the root's `Pick` in the press's
  turn; skein's files part picks, and takes drops and pastes, which
  reach the root once a page draws the composer's files (4.1); the
  shell saves a download as the browser's own, never drawing it.

## 2. The composer's files

### 2.1 Given

- **The root's `Files { files, more }`,** from the host: each file its
  name and either its bytes, read whole, or why it has none, past the
  composer's bound with its size, or unread; and how many more were
  given past the bound's number, unread. The browser's shell gives each
  pick of skein's files part, and each drop and paste once a page draws
  the composer's files (4.1); the terminal's host gives what it reads,
  by its own design.
- **Taken** by the chat's page alone, for a chat in its own copy whose
  composer stands: its copy watch answered a copy
  (`../../tui/pages/copy.md`, 2), the chat open, and the composer
  drawn (`composer.md`). Elsewhere `Files` changes nothing.
- **Attached** in the order given, after those already attached, each
  with its name, its bytes and their SHA-256, worked out as it is
  attached. A file of a name already attached replaces it in its place,
  since the engine keeps one waiting file a name
  (`../../../domain/copies/files.md`, 3.1, *Replaced*).
- **Not attached,** each with the page's notice naming it: a file whose
  name breaks the engine's rule, with the engine's words for the rule
  (`../../forge/files.md`, 1), whatever else it is, so that a name the
  engine would refuse is never attached; a file past the bound, with
  its size; one unread; one past the composer's number (5), counting
  those attached; and the `more` past the host's bound.
  The notice stands under the composer until the next `Files`, Send or
  another page.
- **Removed** by the person, by its name, at rest; while a send is out
  no file is removed. Files given during a send are attached after
  those being sent, and wait for the next Send.
- **Kept with the composer's words** (`composer.md`), and gone with
  them.

### 2.2 Sent

- **Send with files** is allowed with no words, wherever Send with words
  is (`composer.md`), and sends:
  1. each attached file in order, one at a time: its start,
     `SendFile { task, name, size, sha256 }`, then its pieces,
     `FilePiece { task, number, offset, bytes }`, each 65,536 bytes but
     the last, each sent once the one before is answered, and each
     answer read as `../../forge/files.md`, 2 reads it
     (`../../../domain/copies/files.md`, 3.1). Each is keyed, named
     from the chat, the send and the piece, so that a request sent again
     after a lost link is the same request. A file of 0 bytes is whole
     at its start;
  2. then the words, once the last file is answered admitted, as Send
     sends words today, with no change to how. With no words, nothing
     follows: the file's holding wakes the chat
     (`../../../domain/copies/files.md`, 3.3).
- **Each file's state** while it goes: standing, sending with the bytes
  the engine holds, or admitted with its number. Admitted files leave
  the composer as the send ends; the copy watch then lists them
  (`../../../domain/copies/files.md`, 3.2, *Marked*).
- **Refused,** `FileRefused { words }`, or lost, as the client reports
  a keyed request it gave up: the send stops there. The files admitted
  before it leave; the refused file and those after it stay attached;
  the words are not sent and stay. The page's notice names the file and
  says, for a refusal, the engine's words as they are; for the forge's
  `Unknown` answer, which carries no words, and for jig's unknown
  outcome alike, `the engine no longer knows this request`; for an
  answer it can't read, `unexpected file acknowledgement`; for a
  request lost, unconfirmed or unsent, `the engine didn't answer`; and
  for a request the client couldn't take, its reason: too many pending,
  not kept, or already being sent.
- **One send at a time:** Send, and each Remove, wait while one is out.

### 2.3 Never reached

- **A chat closing** erases its waiting files
  (`../../../domain/copies/files.md`, 3.6). The page that held the
  chat's copy answer as it learned of the close, by the chat's end or
  its copy watch answering no copy, keeps the names of the sent files
  that answer listed incoming or waiting, as never reached, until
  another page. A page opened on a closed chat has none.

## 3. Downloading

- **A handed file** the copy answer lists
  (`../../../domain/copies/files.md`, 4.2, 5.1), by its number, at the
  person's act on its line.
- **Read in pieces:** `Read::HandedFile { task, number, from }` from 0,
  each answer's bytes added, `from` where the last ended, until the
  file's size, as `../../forge/files.md`, 3 reads it, with the copy's
  line for the file's name, size and SHA-256 and the bound of 5; a busy
  answer asks again as the page's other reads do. One download at a
  time on a page.
- **Checked:** the bytes' SHA-256 the line's, and the name, size and
  SHA-256 the line's in every answer. Then the root's `Save { task,
  number, name, bytes }`, and the host saves it (4.1 for the browser),
  answering `Saved { task, number, saved }`: handed to the browser,
  written at a path, or failed with why.
- **Not downloaded,** with the page's notice naming the file and why:
  `dropped`, no longer kept; `unknown`; bytes whose SHA-256 isn't the
  file's, nothing saved; the read lost; the save failed. A file dropped
  between two pieces answers `dropped` there.

## 4. The browser

### 4.1 Its shell

- **skein's files part** (skein's `ui/web/effects.md`, 2, *Files*), its
  first application, made at the start with the composer's bound (5):
  its `Picked` given to the root as `Files`, each file `Whole`, `Past`
  or `Unread` as the part reported it; a pick `Refused`, the person's
  cancel among them, is dropped, and nothing changes. Its `Dropped`
  and `Pasted` are dropped too while no page draws the composer's
  files (7): the part's listeners stand on the whole document from the
  start, so a file dropped or pasted anywhere on the page would
  otherwise be attached unseen and sent at the next Send (the user,
  2026-12-06). They are given as `Picked` is once the page draws them.
- **The root's `Pick { files, bytes }`,** asked in the turn of a
  person's press (the composer's Attach), carried by the part's pick
  in that turn, so that the act's event opens the browser's picker.
- **The root's `Save`,** an effect of temper's own (skein's
  `ui/web/README.md`, 12, *Parts for other effects*): the bytes in a
  `Blob` of type `application/octet-stream`, whatever the file's name,
  so that the browser never renders them; an object URL; a link of the
  shell's own, outside the page's tree, with `download` the file's name,
  clicked; the URL revoked once the click has run. Answered `Saved`,
  handed, at once. The page never draws the bytes, since the agent
  wrote them and the page's origin is temper's
  (`../../web/serving.md`, 1, *The page's policy*).

### 4.2 Handed rows

The browser draws each handed file once with the copy line's name and size (`../../../domain/copies/files.md`, 4.2). Place it under the reply from its handing attempt, or at the end of that turn when the attempt ended without reply text. Key by file number, not name. Every kept file offers **Download**, using 3 and 4.1 unchanged. For a name ending in `.html` (ASCII case-insensitive), also offer **Open preview**, a real link to `../../web/handed-preview.md`'s reader by task and file number. It opens a new tab without an opener, can be copied, and never moves the chat. Arrival opens nothing. A confirmed drop marks the row “no longer kept” and removes both actions. A pending copy read does not establish a drop.

## 5. Bounds

- **The composer's bound:** at most 4 files attached, each at most
  1,048,576 bytes, the stock's `forge.chat_waiting_files` and
  `forge.chat_file_bytes` (`../../../domain/copies/files.md`, 6), held
  by the client as `temper ctl` holds them; the engine's refusal says
  where a deployment's figures differ. A download is held whole, at
  most the same file's bound; a larger size is not downloaded.
- **In memory:** the composer's files, at most 4 MiB, and one download,
  at most 1 MiB.

## 6. Testing

Focused, with fuzzy where it says; the browser story for handed files is `../../web/handed-preview.md`, 3. Composer stories wait for its drawing (7).

- **The root's,** in `temper-client-domain-pages`'s tests of the copy:
  files given, attached in order, replaced by name, each kind not
  attached with its notice, a name breaking the engine's rule among
  them, taken on a chat in its own copy alone; Send sending each file's
  start and pieces in order, then the words, or no words; a refusal, a
  lost request, the forge's `Unknown` and jig's unknown outcome, and an
  answer it can't read each stopping the send with the words 2.2 gives
  it; the files never reached at a close; a download read in pieces,
  checked and saved, and each way it is not downloaded. The protocol's
  own tests are `../../forge/files.md`, 5.
- **The client world:** a person's file given and sent with words, the
  engine admitting it and the chat's turn waking for both; a file the
  chat hands downloaded whole through `Save`.

- **Handed rows:** two same-named handings on different attempts, an attempt with no reply text, the suffix rule, pending and confirmed drops, exact-byte download, and a copyable preview link that leaves the chat where it was.

## 7. Later

- **What the browser draws** of these files: the composer's files and their notices, Attach and each
  file's removal, a send under way, sent files' lines and the names never reached. This document is the mechanics
  beneath them; the terminal's file commands and pane are in
  `../../tui/pages/README.md`, 2, and `../../tui/pages/copy.md`, 10.1.
  Until the browser's own design its page draws
  none of those incoming files; its handed rows are 4.2.
- **The deployment's figures** for the composer's bound, read from the
  engine, where a deployment raises them past the stock's.

## 8. Open questions

None.

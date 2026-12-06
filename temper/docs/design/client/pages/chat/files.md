# A chat's files in the root

Provisional, 2026-12-06, from `../../../draft/chat-files.md`, 7 and 10,
on the engine's part (`../../../domain/copies/files.md`). The client
root's part of the files between a chat in its own copy and its person,
both clients' alike: the files held for the composer's next send (2),
the send that carries them in pieces before the words (3), and a handed
file read whole (4). It is mechanics alone. What the terminal and the
browser draw of it, how a person picks a file, the words for a size and
where a download is written (the draft's open question 12.3) are the
user's to design, after this foundation (the user, 2026-12-06: "just
build the foundation ... the engine part and the common client part,
that only takes care of the mechanics, no actual final user-facing
TUI/web-UI work yet"). The copy's lists, `CopyAnswer.sent_files` and
`handed_files` (`../../../domain/copies/files.md`, 5.4), already reach
both clients in the copy's watch (`../../tui/pages/copy.md`, 2).

## 1. In one page

- **Files held** (2): a chat in its own copy keeps the files its
  composer will send, each a name and its bytes, set whole by an act as
  the composer's words are.
- **The send** (3): `Act::Send` with files held sends each file in
  order, a start then its pieces, each once the one before is answered,
  then the words; a refusal or a lost answer ends it, nothing more sent
  and everything still held.
- **A handed file read whole** (4): an act reads one handed file in
  pieces, checks its SHA-256 and keeps its bytes for the client to take.
- **Nothing is stored:** each is the page's state, gone with the page.
  The engine keeps what it admitted.

## 2. Files held for the next send

- **Which chats:** a chat page whose copy watch answered a copy
  (`../../tui/pages/copy.md`, 2). On any other page, and on a chat with
  no copy or whose watch hasn't answered, the act holds nothing.
- **The act:** `Act::MessageFiles { files }`, each file a name and its
  bytes, in the order the send takes them, replacing every file held; an
  empty list holds none. The root takes the name as given: the engine
  refuses one breaking its rule (`../../../domain/copies/files.md`, 2,
  *Names*), and a name given twice is sent twice, the later replacing
  the earlier there (its 3.1, *Replaced*).
- **Its bounds,** the client's own while it reads no deployment's
  figures (7): at most 4 files, each at most 1,048,576 bytes, the
  stock's `forge.chat_waiting_files` and `forge.chat_file_bytes`
  (`../../../domain/copies/files.md`, 6). An act past either holds
  nothing and leaves what was held.
- **Read by the client:** the page says which files it holds, name and
  size, so that a client shows them and sees whether its act held them.
- **While a send is under way** (3), the act changes nothing: the files
  held are the send's.
- **Emptied** once every file of a send is admitted, and kept on any
  other end.

## 3. The send

- **`Act::Send` with files held** on a chat in its own copy: first a
  check that the words could go as `Act::Send` sends them today (within
  the person's bound, the chat taking a message from them); where they
  couldn't, nothing is sent, files included. Then each file in its
  order: `SendFile { task, name, size, sha256 }`, then its pieces,
  `FilePiece { task, number, offset, bytes }`, each 65,536 bytes but the
  last, at the offset the engine's last answer reached
  (`../../../domain/copies/files.md`, 3.1), each request sent once the
  one before is answered. A file of 0 bytes is whole at its start.
- **Then the words,** once every file is admitted: the composer's words
  as they stand then, sent as `Act::Send` sends words, with its outcome
  and its line in the conversation. With no words, the send ends with
  the files: the chat's next turn wakes for them (its 3.3).
- **With no files held,** `Act::Send` is as it was.
- **Keyed by name:** each request is keyed (jig's
  `protocol/client/README.md`, 3) with a name of its own, made from a
  number the root draws for the send as it starts, the file's place in
  the send and the bytes the request reaches (0 for a start), as `temper
  ctl task message --file` names its requests: a resend after a lost link
  returns the engine's first answer, and a later send of the same file is
  a new request.
- **One at a time:** while a send is under way, `Act::Send` does
  nothing more; the composer's words may still change (2 holds the
  files).
- **Its ends,** the page's to read until the next send or another page:
  - *Sent:* every file admitted, each with its number K from the
    engine's answer, then the words' outcome as today.
  - *Refused:* the file it stopped at and why, the engine's words
    (`FileRefused`) as they come, or jig's refusal record kept whole as
    an accept's is (`../../tui/pages/copy.md`, 5). No more files and no
    words; the files and words stay held. Files admitted before it stay
    waiting in the engine and listed in the copy's `sent_files`; a send
    again replaces them (its 3.1, *Replaced*).
  - *Lost:* an answer that came as no answer, kept as *Refused* keeps.
  - *An answer the root can't take* (a number or reach other than the
    request's, as `temper ctl` checks): ended as *Lost*.
- **Under way,** the page says which file is being sent and the bytes
  the engine holds of it, so that a client says what is happening.
- **Leaving the page** ends a send under way with the page: nothing more
  is sent, and what the engine admitted stays waiting.

## 4. A handed file read whole

- **The act:** `Act::ReadHandedFile { number }` on a chat page whose
  copy watch answered a copy: `Read::HandedFile { task, number, from }`
  (`../../../domain/copies/files.md`, 5.1) from 0, then again from each
  answer's end until the file's size.
- **Checked:** the name, size and SHA-256 the same in every answer, and
  the SHA-256 of the bytes whole the answers' one.
- **A transient end** is asked again as the pane's reads are
  (`../../tui/pages/copy.md`, 10, *Which answer stands*), waiting longer
  each time to the same most.
- **One at a time:** while a read is under way, the act does nothing.
- **Its bound:** a file whose size is past 1,048,576 bytes, the same
  client bound as 2's, is read no further.
- **Its ends,** the page's to read, kept until the next read or another
  page:
  - *Read:* the number, name and bytes whole, for the client to take
    (the terminal's host to write, the browser to download).
  - *Dropped:* the chat no longer keeps it.
  - *Unknown:* the chat never handed that number.
  - *Mismatch:* the bytes don't match the SHA-256, or the answers
    disagree on the file.
  - *Too large:* past the client's bound, its size said.
  - *Refused:* the read refused, as `task show` refuses, its record
    kept whole.
- **Under way,** the page says which file is being read and the bytes
  read so far.

## 5. Testing

Focused, in `temper-client-domain-pages`'s tests of the copy, with its
fakes: files held and replaced, refused past either bound and while
sending; a send of two files, each in pieces in order, then the words,
and the files emptied; a send of files alone; a refused file stopping
the send with no words, everything still held; a lost answer; the keyed
names unchanged on a resend and new on a second send of the same file;
words that couldn't go sending no file; a handed file read whole in
pieces and checked; `dropped`, `unknown`, a mismatch, a file past the
bound, a refusal, and a transient end asked again. Nothing in the
browser, process or live tiers until the clients' parts.

## 6. Later

- **The clients' parts:** what the terminal and the browser draw of the
  files held, a send under way and its ends, the copy's lists and a
  read's end; how a person picks a file; a size's words; and where the
  terminal writes a download, the draft's open question 12.3, all the
  user's (the draft's 7).
- **Several sends queued,** one after another, if a client asks for it.

## 7. Open questions

- **The client's bounds** (2 and 4) are the stock's figures while the
  client reads no deployment's: a deployment raising
  `forge.chat_file_bytes` or `forge.chat_waiting_files` reaches the
  clients once they read its figures. Default: the stock's.

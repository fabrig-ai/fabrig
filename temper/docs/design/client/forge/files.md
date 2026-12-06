# A chat's files on the client's wire

Provisional, 2026-12-06, from `../../draft/shared-layer.md`, 4. The
protocol a client runs to send a chat its person's files and to read
back a file the chat handed (`../../domain/copies/files.md`, 3.1 and
5.1), written once, in `temper-client-domain-forge`'s `forge::files`
beside `forge::family`, and run by both of the crate's clients: the
root, for a chat's page (`../pages/chat/files.md`), and `temper ctl`
(`../../domain/copies/files.md`, 5.2 and 5.3). The module holds the
protocol's rules and readings; when a request goes, how it is keyed and
named, and what is said or printed stay with each client (4).

## 1. Bounds and the name

- **A piece** is 65,536 bytes, the wires' own bound
  (`../../domain/copies/files.md`, 6): a piece sent and a piece read
  alike end at its offset plus 65,536, or at the file's size.
- **A file's name** keeps the engine's rule, 1 to 128 bytes of UTF-8
  with no `/`, no control character, not starting with `.`
  (`../../domain/copies/files.md`, 2, *Names*). The module holds the
  rule and the engine's words for it, so that a client refuses a name
  the engine would refuse before it sends anything, in the same words.
- **A download's bound** is its caller's: a size past it is refused
  before a byte is taken; a caller with none reads what the deployment
  hands.
- **Decoding limits** are the caller's too, passed to each reading.

## 2. A send

- **A step** of one file's send is its start or a piece at the offset
  the engine holds. It gives the request it sends, `SendFile { task,
  name, size, sha256 }` or `FilePiece { task, number, offset, bytes }`
  with the piece's bytes, and the bytes the engine holds once it is
  answered: 0 at the start, the piece's end at a piece.
- **An ack,** `FileSent { task, number, received, admitted }`, is read
  against the step it answers: the chat the step was sent to; a number
  not 0, at a piece the step's; at the start 0 bytes held, at a piece
  the piece's end; and admitted exactly when it holds the whole file.
  It reads as admitted with the file's number, as the next piece at the
  bytes held, or as unexpected. A file of 0 bytes is admitted at its
  start.
- **An answer** to a step reads as one of four: sent, with its ack;
  refused, with the engine's words as they are (`FileRefused`);
  unknown, the forge's `Unknown` outcome, which carries no words, the
  engine keeping no answer to the request; or another outcome, a jig
  outcome or a family answer that is none of these or doesn't decode,
  which the caller reads from jig's outcome as it does today.

## 3. A download

- **Started** from the file's number, with its name, size and SHA-256
  where the caller knows them, from the copy's line, and the bound. A
  known size past the bound refuses it before any read.
- **Read** in pieces, `Read::HandedFile { task, number, from }` from 0,
  each next read from where the last piece ended.
- **A piece is taken** where its name, size and SHA-256 are those
  known, or the first piece's where none were; its `from` is where the
  download stands; its bytes run to the piece's end, no more, no fewer;
  and its size is within the bound. Any other piece refuses the
  download as disagreeing. It holds the bytes taken and never room for
  bytes not yet taken.
- **Whole** once its bytes reach the size, a file of 0 bytes at its
  first piece, and given only once their SHA-256 is the file's;
  otherwise refused, and none of its bytes given.
- **Refused** too for `dropped`, for `unknown`, and for an answer that
  doesn't decode. A busy, lost or otherwise unread readout is the
  caller's (4).

## 4. What each client keeps

- **The root:** its attachments and their notices, its keys and its
  requests' names, one download at a time and its busy backoff, its
  bound of 1 MiB on a download, `Save` and `Saved`
  (`../pages/chat/files.md`).
- **`temper ctl`:** its calls, keys and names, its wait, its printed
  receipts and exit statuses, its read that explains a hidden task, its
  stdout or file, and no bound on a download
  (`../../domain/copies/files.md`, 5.2 and 5.3).
- **The same in both,** where they differed: each checks a name before
  anything is sent; each says the forge's `Unknown` as the engine no
  longer knowing the request; each reads a busy piece again at the same
  offset, each by its own timer.

## 5. Testing

Focused, in `temper-client-domain-forge`'s tests: each ack accepted or
refused, at the start and at a piece; each answer's reading; names at
each edge of the rule; a download's pieces taken and refused, a file of
0 bytes, a size past the bound, known and learnt from its first piece,
a disagreeing piece and a SHA-256 that doesn't match. Each client's own
tests: `../pages/chat/files.md`, 6, and `../../domain/copies/files.md`,
9.

## 6. Open questions

None.

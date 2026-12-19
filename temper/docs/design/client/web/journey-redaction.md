Contract: what `temper-client-journeys print` takes out of a person's browser or terminal recording, what it refuses and what it leaves, before it writes any page; every person who records temper and shares the printed pages depends on it.

# A journey's redaction

`temper-client-journeys print FILE OUT` redacts before its replay's proof. It reads the
recording as its lines, and every byte field of each. It writes
nothing and prints no original. A browser's saved file already holds
the *link* and the *stored* replaced: their values are `x`s
alone, which are no original, so `print` counts none of either. It
scans the redacted records, proves them against the redacted saved
marks while scanning the pages drawn at each turn's end, then prints
and scans the documents before writing into OUT. Nothing is put in
after the proof to replace varying facts; no recording is written and
OUT is outside both repository journeys roots.

- **The originals:**
  - *link:* the `secret` record's value;
  - *stored:* each `stored` record's value, and each `save` of the
    stream's record (jig's `STREAM_KEY`), the same credential as it is
    issued. Such a value is a `Kept`: its head stands, so that the host
    still reads it, and its `record` is the original. A value that isn't
    one is an original whole;
  - *typed:* each value of an act whose event shows a secret's length
    (`Secret { len: N }`), such as a typed key or a pasted sign-in;
  - *given:* each `--redact TEXT`, supplied by the person for any other
    text they want left out; no capture path is supplied implicitly;
  - *approval*, *credential* and *bearer:* the TUI's, the approval's
    secret, the credential the TUI takes and the bearer every exchange
    carries ([`../tui/README.md`](../tui/README.md)), which a browser's recording
    never gives. They are sought as every original is, and reach the
    shared code from the TUI's lines through `Originals::new` and
    `redact_field`.
- **The replacement** is `x`s, one for each byte, so that every frame,
  length prefix and base64 run keeps its size. Surrounding spaces, tabs,
  CRs and LFs of a typed or given original stand, outside it: the client
  trims them from a sign-in's paste before it carries the value, and a
  key's field carries them with it, including a pasted trailing newline.
  Both whole-value and trimmed-value digests are replaced.
- **Where:** every original is sought in every field, longest first, in
  these forms: its bytes; percent-encoded, either hex case, for a URL's
  query; `dom::print`'s escapes, for a mark's html; and Rust's Debug
  escapes, for an event's print. Its sha-256, with those spaces and
  without them, is sought as well and becomes the replacement's:
  `AddKey`, `ReplaceKey` and `FinishSignIn` carry the digest of the value
  they carry.
- **A form's size:** in a framed field (a `heard answered` body, a
  stream's record, an `exchange` body, a `save` or `stored` key or
  value, and `written`, `unwritten` and `erase`) a form becomes `x`s of
  its own length. In any other field, which no length prefix counts, it
  becomes the replacement.
- **Typing:** the recorder keeps each input act, so a typed value
  shorter than 4 bytes, or the head of a longer typed value, is replaced
  in its own act alone, and sought nowhere else. The view draws a secret
  field's value empty, so no mark holds it.
- **A stream's pieces are joined first.** A `heard piece` is a fetch's
  chunk: it may end in the middle of a `data:` line, an original or a
  base64 group. Between an `open` or `heard opened` and the next, the
  pieces are one stream of bytes, cut into its lines; each `data:` line's
  canonical base64 is decoded to its record, replaced there, encoded
  back, and the bytes cut where the pieces ended, so that the
  replay is given the chunks it was given. A `data:` line that doesn't
  decode refuses the recording, by the line of the piece it starts on. A
  last line that the recording's end cuts short is decoded by its whole
  groups, the rest kept as text.
- **The rest is the proof's:** the host derives what it asks from what
  it heard, so a consistent replacement replays as the original did. An
  ask is proved, then: what is left of a typed value in an exchange
  differs from what the replay asks and is refused. A report is
  only replaced and scanned (below, *The last scan*).
- **What `print` reports:** the count of each kind of original, and of the
  places replaced.
- **A real deployment serves its own bundle,** enabled for recording
  by the page setting or `--record`.
- **Email addresses** are neither replaced nor refused unless a
  `--redact` names them: they may stand in a person's printed pages.
  Read the pages before sharing; the last scan's limits are
  below, *What is left to the person*.

## The last scan

Before any page is written, `print FILE OUT` scans the redacted
records, the pages the proof draws and the documents to be printed.
The record scan comes before the proof; the drawn-page scan runs at
each turn's end during it; the printed-page scan follows the printing
replay.

- **Where it looks:** every field of each line, a stream's records
  decoded and its other text among them; each run's text and its
  writing call's input, joined by their offsets (`RunText`,
  `WritingCall`; `jig/docs/design/protocol/client/README.md`), since a
  model's stream splits a token across deliveries that no one line
  shows; the page the
  replay drew at each turn's end, its escapes read back, so that what a
  page joins is seen, and each printed page.
- **What it refuses:**
  - *an original:* any form of a sought original (above), or its sha-256;
  - *a key:* `sk-`, then at least 20 of `[A-Za-z0-9_-]`;
  - *a JWT:* three base64url parts joined by `.`, the first beginning
    `eyJ`, each at least 8 long;
  - *a bearer:* `Bearer `, any case, then at least 16 of
    `[A-Za-z0-9._~+/=-]`;
  - *a code:* `code=`, not after a letter or digit, then at least 8 of
    `[A-Za-z0-9._~%+/-]`;
  - *a refresh token:* `refresh_token`, up to four of `"`, `\`, `:`, `=`
    and spaces, then at least 8 of `[A-Za-z0-9._~%+/-]`.
- **A value of `x`s alone is a redacted value,** and passes.
- **A key inside a word is none:** `sk-` after two bytes of
  `[A-Za-z0-9_-]` (`task-pages`) doesn't match. One such byte may be a
  field's length prefix, which reads as a letter or a digit: a 51-byte
  key's reads `3`.
- **A refusal** names the record and the kind, never the bytes:
  the line and its record's kind, and where in it (a field, a stream's
  record, a run's text) or the turn or page that drew it. Nothing is
  written. An original is taken out by `print`, so a refusal of one is
  a split or a fault; a shape within one field can be taken out by a
  `--redact` before another print.

## What is left to the person

The scan's shapes aren't all a secret could be. `--help` says so, and
`print` repeats the caution after its counts and destination. Stated here so that a person knows
before they record:

- **Any other private text** (a name, a host, a token of another shape)
  stands unless a `--redact` names it: read the pages before sharing.
- **Split across deliveries:** a run's text or a writing call's input is
  seen, joined, and refused, but not replaced: a `--redact` can't reach
  it. A person must make a recording that leaves that text out. Text split over any other records
  is seen only where a page draws it whole at some turn's end; if none
  does, it isn't seen.
- **Part of a secret** isn't sought: a key's last four on a page, or an
  original's head cut off by the recording's own end.
- **Other encodings** aren't sought: an original base64-encoded inside a
  field, say. No client exchange compresses what it carries.
- **A value the client reshapes** before it carries it isn't found whole.
  A GitHub App's key has its armour's line breaks restored, so its
  exchange no longer matches and the file is refused. Such a step
  cannot be printed from that file.
- **A `stored` request:** a request's `Kept` record, in flight at a
  reload, doesn't read as `x`s, so the replay fails and the file is
  refused: reload a settled page.
- **What the person holds:** the saved FILE keeps every original but
  the browser's link and stored, a typed value among them, so it
  stays out of the repository and goes once it is printed; a
  `--redact TEXT` stands in the shell's history. The printed pages stay
  outside the repository's journeys too.

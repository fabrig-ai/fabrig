# A paste into the box

How the TUI's box (`README.md`, 1, *The box*) takes a paste. It takes the whole paste, up to what one message holds. A paste of several lines, or a long one, stands as one placeholder for its text, as Claude Code and Codex show one. The message is sent with each placeholder's text in its place. This is the user's request of 2026-12-04. A 25-line answer pasted into a chat's box was sent as its first 512 bytes, cut mid-word, with its lines run together.

## 1. The paste

- **Whole, up to a message:** the TUI's terminal takes a paste of up to
  the client's `long_text`, 131,072 bytes, the most a composer's words
  hold (`../README.md`, 4; `../../view.md`, 4). A longer one is skein's
  `PasteTooLong` (skein's `ui/keys.md`, 1), never a cut paste. The
  sign-in's link field keeps its own 512 bytes (`sign-in.md`, 1, *The
  paste*).
- **Its line breaks:** CR LF, CR and LF are each one LF in what the box
  keeps of a paste. Nothing else in it changes. Terminals commonly send
  a pasted line break as CR. Both the TUI and the web draw a message as
  a paragraph for each line ended by an LF, so CR-broken lines ran
  together.
- **Text or a placeholder:** set a paste's trailing line breaks aside
  first. If it then holds a line break, or is longer than 800
  characters (Claude Code's threshold), it stands in the box as one
  placeholder, put in at the caret as typed text is. Any other paste
  goes in as text, its trailing line breaks dropped, as before. One
  that is then empty does nothing.
  - *The placeholder:* `[Pasted text #N +L lines]`, with `+1 line` for
    one line. These are the TUI's own words, drawn in the box's paint.
    - N numbers it within the message: one more than the highest number
      among the box's pastes, or 1 with none.
    - L counts the paste's lines: its line breaks, plus one where text
      follows the last. A 25-line answer reads `+25 lines` whether or
      not it ends in a line break.
  - *The paste kept:* `Tui` keeps the box's pastes, each with its number
    and its text, every line break kept, trailing ones too.
    - A paste stands while its placeholder stands in the box's words.
      Before a paste is taken, those whose placeholder the words no
      longer hold go, so a box's pastes together never pass the bound
      below.
    - A box keeps at most `limits::PASTES`, 16. With that many, another
      paste goes in as text.
- **Around it:** the placeholder is text in the box.
  - The person types before and after it, pastes more, and moves the
    caret through it a character at a time.
  - Ctrl-w, Ctrl-k and the other deletions take it as any text.
  - One edited inside no longer reads as its paste's placeholder. It is
    sent as the words it then reads, and its paste goes.
- **Backspace,** with the caret right after a placeholder of one of the
  box's pastes, takes the whole placeholder out, and its paste goes. The
  caret stands where the placeholder began. The host reads this
  Backspace before skein's key reader (`../host.md`, 1, *A key*).
  Elsewhere, Backspace is skein's.
- **Kept with its words:** a box's pastes go with its words when the
  person leaves its screen, and come back with them (`README.md`, 1,
  *Its words kept*).
- **The message** is the box's words with each placeholder of one of
  its pastes replaced by that paste's text. A placeholder that stands
  twice gives its text twice.
  - It is what Enter acts on (`README.md`, 1, *Enter*), a command's
    words such as `/ask WORDS` among them, and what is sent.
  - Words that Enter leaves in the box stand as they did, placeholders
    and pastes kept. This covers words kept before the sign-in lands
    and words that are refused.
  - The conversation then shows the message whole, a paragraph for each
    line (`chat.md`, 1), as the web shows it
    (`../../pages/chat/conversation.md`, 1).
- **Bounded by one message:** the bound is what one message holds on
  the web, `Me`'s `words_bytes`, once `me` is read (`../../view.md`, 4):
  the engine's `people.words`, what one message to an agent holds,
  106,462 bytes on a fresh box (jig's `protocol/limits.md`, 9, *A
  person's words*; the user's request of 2026-12-05, a 10 kB paste
  refused at 8,192). Before that, it is `long_text`. A paste that long
  folds into its placeholder (above), so the box stays usable. How far over is counted as the web
  counts it: the characters past the bound (`temper-client-domain-pages`'s
  `composer::over`).
  - *A paste* that would take the message past the bound is refused
    whole, and the box stays as it was. The notice (`README.md`, 1,
    *The notice*) says "Not pasted: that's N characters over what one
    message holds.", with "1 character" for one, and N grouped as the
    web groups it ("3,200").
    - `PasteTooLong` gives "Not pasted: that's more than one message
      holds."
    - Here the TUI departs from the web's composer, which keeps words
      past the bound and says how far over they are. The request asked
      for a paste over the bound to be refused, since the box shows the
      placeholder, not the words.
  - *Enter,* where it sends the message (a chat's or a talk's message,
    a new chat's or a place's first words), sends nothing past the
    bound. The box stays as it was, and the notice says "Not sent:
    that's N characters over what one message holds.", where the root
    alone would refuse it without a word. A command with a bound of
    its own, such as `/tell`'s, keeps its own words (`README.md`, 2).
- **Not a message:** while the box renames a chat (`chat.md`, 1,
  *Renaming*), a paste goes through skein's key reader, as before,
  within the name's own bound.
- **Its tests:** these are the host's rows (`../../testing.md`, 3).
  - A one-line paste of 600 bytes into a chat's box is kept whole.
  - A 25-line paste broken by CR is drawn as `[Pasted text #1 +25
    lines]` and sent as its 25 lines, broken by LF. The chat then draws
    a paragraph for each line.
  - Two pastes are numbered 1 and 2, with words typed around them.
  - Backspace after a placeholder takes it out whole, and Enter then
    sends the rest.
  - A paste past the bound is refused with its notice, and the box is
    unchanged. So is `PasteTooLong`.
  - A paste of 100 kB into a talk's box at a fresh box's bound is taken
    as its placeholder, sent, and read back whole; one past
    `tasks.message_bytes` is refused with its notice.
  - Enter past the bound sends nothing, with its notice.
  - The pastes are kept across leaving the screen and coming back.
  - The link's field keeps 512 bytes of a longer paste.
  - The run's terminal takes a paste of `long_text` bytes.
  - The journey `launchpad-chat` ends with a three-line paste into the
    chat's box, its placeholder drawn, and the message sent, drawn
    whole (`../journeys.md`).

## 2. Later

- **A placeholder as one character:** →, ← and Delete moving over or
  taking out a placeholder whole, a paint of its own, and Ctrl-y
  putting a deleted one back with its paste. Default: when the user
  asks for them on a recorded frame.

# A goal's provenance

A goal's words may name a draft and a chat. Work starts in a way
(`ways/README.md`, 2), and a way can receive documents as input
(`copies/offers.md`, 3). The old Start goal sheet is retired
(`../client/pages/goal.md`, 3).

## 1. The lines

- **`Draft: PATH`** names the repository path of a draft; **`Chat: TN`**
  names a chat by task number. These are lines in the goal's words, not
  stored fields of their own. Ended goals keep the words the sheet wrote.

## 2. One reading

- **The first of each:** a goal's draft is the first line of its words that starts with `Draft: `, its path the rest of that line with trailing ASCII whitespace, a `\r` included, dropped; a first line whose path is then empty names no draft. Its chat is the first line that starts with `Chat: T`, where that line's rest, trailing ASCII whitespace dropped, is a decimal that fits a `u64` with no leading zero; where the first is anything else, the goal names no chat, whatever a later line says. A line counts only from its start: a phrase inside a line never does.
- **One function each:** `temper-client-protocol-wire`'s `goal_draft(words: &[u8]) -> Option<&[u8]>` and `goal_chat(words: &[u8]) -> Option<u64>`, pure, beside the goal's words constants (`agent/tools-goal.md`, 1), the lowest vocabulary the client and the engine both name. Every reader takes them, and none reads the lines another way:
  - the goal's page, through `goal::draft_of` (`../client/pages/goal.md`, 2);
  - its closer's landing words (`forge/branches-closer.md`, 1, *Land*);
  - late-red filing, which keeps the path on the change's row within 256 bytes (`red-findings.md`, 3).
- **Why the first, not the last:** code's lines come before any words a person or an agent wrote, so wherever code wrote a line, the first of its kind is code's: a chat's document holding a `Draft:` line, or a request quoting one, can't move a goal's draft or its chat. Read last, a line in a request or a document, which follow code's, would win.

## 3. A line the person typed

- The retired sheet refused embedded provenance lines in typed words,
  since it supplied its own lines. A start in a way does not use this
  sheet. Readers take the words as kept, by the rule in 2.

## 4. Older goals

- **Read as they were:** a goal started before code wrote the lines ahead has them after its words: "Build PATH.", then `Draft: PATH` and `Chat: TN`; a chat's, after its snapshot. Read by section 2's rule, its first line of each is its draft and its chat, so its page, its landing and a late red name what its closer and its filing named before; the page agrees with them, where it read the last.
- **No stored form moves:** the lines are a task's words, kept as written, and no wire or store family changes. A client of the build before reads the new words as any words.

## 5. Later

None.

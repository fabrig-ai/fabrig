# Steady pages, temper's side: contracts

Goal S2 of `temper/docs/design/draft/steady-pages.execution.md`: the
shapes its changes share and no other area reads. No lasting document
cites this one; a last change of the goal deletes it with its status.

## 1. The need part

Made by the change that adds the kind; read by the change that moves
Home's and Work's needs to the project's needs watch.

- `temper_client_protocol_wire::NEED_PART: u32 = 5` and
  `temper_client_protocol_wire::NEED_PART_BYTES: u32 = 1024`, beside
  `CHANGE_PART` and `CHANGE_PART_BYTES` (`parts.md`, 2).
- `temper_client_protocol_wire::v1::NeedPart`, generated from the schema's
  `versioned record NeedPart { requester: option ChangeFrom milestone:
  option ChangeFrom goal: option ChangeFrom }` (`parts.md`, 3), with its
  decoder beside the other parts' (`decode_goal_part`'s form).
- `temper_client_domain_forge::parts::need(entry:
  &jig_client::contract::InboxEntry) -> Option<NeedPart>`: the row's first
  part, `Some` for a value under `FORGE` at `CLIENT_VERSION` that decodes,
  `None` for anything else, as `parts::goal` reads a `TaskLine`'s. The
  project's needs watch asks `parts::asks(NEED_PART)` as its one part.

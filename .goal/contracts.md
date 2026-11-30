# Contracts: an owner links their forge account outside a box

Shapes this goal's changes share, binding while it runs. The lasting
design is `temper/docs/design/domain/forge/adoption-person.md`, sections
2 to 4, `temper/docs/design/domain/forge/adoption.md`, 3, and
`temper/docs/design/protocol/store.md`, 2; this file holds only what
two changes meet at. Names are in the crates they're written in;
`vocabulary` is `temper-engine-domain-forge-vocabulary`, `forge` is
`temper-engine-domain-forge`.

## 1. A person's link in the forge domain

Made by the links' change; read by the root's lookups and by the
exchange's wiring.

- **The forge's record** (`vocabulary`, `ForgeRecord`) gains
  `link_client: Option<Box<[u8]>>`, the forge's OAuth2 application's
  client ID: 1 to 255 bytes, each a printable ASCII byte other than
  space; stored as family 25's added field, default none
  (`protocol/store.md`, 2). Nothing in the links' change writes it but
  a restore; the exchange's wiring writes it at `LinkClient`.
- **The links held:** the forge `Domain` keeps each person's link, by
  forge then person, and by forge then user, restored from family 59
  `PersonLink` with the forge's records.
- **Two readers, pub on the forge `Domain`,** each applying
  `adoption-person.md`, 3's order, the box's link first:
  - `pub fn linked_person(&self, forge: u16, user: u64) -> Option<u64>`:
    the party a link answers for `user` on `forge`, the box's or a
    person's own; none where no link answers.
  - `pub fn linked_user(&self, forge: u16, person: u64) -> Option<u64>`:
    the user a link answers for `person` on `forge`; none likewise.
  - The existing `link(forge)`, the box's link alone, stays for its
    readers.
- **One decision makes a link,** in `forge`'s `link.rs`:
  `pub(crate) fn person_link(d: &mut Domain, forge: u16, person: u64,
  user: u64, at: u64, out: &mut Queue<Request>) -> Linking`, `at` the
  decision's wall in ms. It saves and erases `PersonLink` rows and
  notes the log in that decision.
- **`Linking`,** in `vocabulary`:
  `pub enum Linking { Linked { was: Option<u64>, from: Option<u64> },
  Same, Writer, Full, Ended }`: made, `was` the person's former user on
  that forge and `from` the party that held this user before, each
  none if none; the same link already; refused as the forge's retained
  writer; refused, `bindings` links held on that forge; the forge
  unknown or ended. Nothing changes but on `Linked`.
- **The log:** `Request::PersonLinkNoted { forge: u16, person: u64,
  note: PersonLinkNote }`, `pub enum PersonLinkNote { Linked { user:
  u64 }, Replaced { was: u64, user: u64 }, Taken { from: u64, user: u64
  }, Writer { user: u64 }, Full { user: u64 } }`, printed by the shell
  as the box's `LinkNoted` is, one line each.

## 2. The exchange between the forge domain and the service

Made by the exchange's change in `vocabulary` and
`temper-engine-service-component`; the wiring's change sends and hears
them. `Token` is `skein_lib::Token`, as `Request::Install`'s `request`.

- `Request::LinkStart { forge: u16, person: u64, request: Token,
  client: Box<[u8]>, place: Place }`: the start (`adoption-person.md`,
  4), `place` the forge's record's.
- `Event::LinkStarted { forge: u16, request: Token, answer: LinkStart }`,
  `pub enum LinkStart { Address(Box<[u8]>), Busy, NoWeb }`: the address
  to open, at most 2,048 bytes; `setup.states` starts held; the place
  names no `web`.
- `Request::LinkFinish { forge: u16, person: u64, request: Token, code:
  Box<[u8]> }`: the finishing code as the person sent it.
- `Event::LinkFinished { forge: u16, request: Token, answer:
  LinkEvidence }`, `pub enum LinkEvidence { User { person: u64, user:
  u64, login: Box<[u8]> }, Unknown }`: the evidence the code holds, for
  the person who started it, its code then spent, `login` 1 to 255
  bytes as the forge gave it; or unknown, nothing spent.
- **The code:** 10 characters, each one of
  `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, drawn fresh; `LinkFinish`
  compares it in constant time, after upper-casing and dropping one
  `-` the page may print in its middle.

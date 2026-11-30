# The engine's other peers: the goal's contracts

2026-11-30. The shapes the changes of goal 19173 share while they build [peers.md](peers.md): the ports' enums, the core's wrappers, and which change moves which of today's cases. No lasting document cites it; the goal's last change deletes it.

## 1. The engine's enums

```rust
// jig-domain-core-vocabulary: engine, beside vocabulary.md 2.4 to 2.7's cases
pub enum In {
    /* Store, Connector, Host, Hosting, Resume, and Core until section 6 */
    Party(party::In),
    Account(jig_domain_accounts::Event),
    Application(application::In),
}
pub enum Peer {
    /* Store, Connector, Host, Application, Resume */
    Party(party::Out),
    Account(jig_domain_accounts::Request),     // always under Out::Now
    Hosting(host::Assemble),
}
```

`party` is a new module, `engine/party.rs`; `application` and `host` gain the cases below. A record named below by today's case keeps that case's fields, types and order; the types stay where they are (`Carrying`, `WatchRefusal`, `Claimed` and the rest in `vocabulary.rs`). Each case leaves under the mark the core gives it today: H is `Out::Held`, N is `Out::Now`.

## 2. The parties' port

```rust
// jig-domain-core-vocabulary: engine::party
pub enum In {
    SignIn { /* Event::SignIn's */ },
    Whose { reply_to: ReplyTo, sign_in: u64 },          // people::Event::Whose's
    SignOut { reply_to: ReplyTo, sign_in: u64 },        // people::Event::SignOut's
    Act { act: Box<ops::Act>, carrying: Option<Carrying>, models: Box<[Box<[u8]>]> },  // Event::Act's
    Read { reader: reads::Reader, read: reads::Read },  // Event::Read's
    Watch { /* Event::Watch's */ },
    WatchRun { /* Event::WatchRun's */ },
    Unwatch { watcher: Token },
    Delivered { watcher: Token },
    StreamDelivered { watcher: Token },
    PublicRead { reply: ReplyTo, read: PublicRead },
}
pub enum Out {
    Reply { to: ReplyTo, reply: people::Reply },        // H, Held::PeopleReply
    Read { /* Held::Read's */ },                        // H
    Delivery { /* Held::Delivery's */ },                // H
    WatchEnded { /* Held::WatchEnded's */ },            // H
    WatchRefused { /* Now::WatchRefused's */ },         // N
    SignInRefused { to: ReplyTo },                      // N
    RunText { /* Now::RunText's */ },                   // N
    Result { /* Held::Result's */ },                    // H
    NeedArrived { /* Held::NeedArrived's */ },          // H
    CarriedUnused { number: u64 },                      // H
    SourceSignedOut { /* Held::SourceSignedOut's */ },  // H
    PublicRead { reply: ReplyTo, answer: PublicAnswer },// H
    ApplicationDelivery { /* Held::ApplicationDelivery's */ },     // H
    ApplicationWatchEnded { /* Held::ApplicationWatchEnded's */ }, // H
    Applied { to: ReplyTo, connector: u16, token: Token },        // H
}
```

A public read's wait, today's `Held::PublicWait` and `Event::PublicDurable`, becomes the engine's continuation (section 5) in the same change.

## 3. The application's port

```rust
// jig-domain-core-vocabulary: engine::application, beside vocabulary.md 2.6's Numbered, Start and Refused
pub enum In {
    Period { project: u32, period: u64, budget: u64, next: Option<Wall> },
    Stopping,
    Settling,
    Charters(ProjectCharters),                          // Event::ProjectCharters
    MoveRecipes { root: u64, recipes: Box<tasks::Recipes> },
    Act { act: Box<ops::Act>, carrying: Option<Carrying>, models: Box<[Box<[u8]>]> },  // the deployment's, by the application
    PersonTask { /* Event::PersonTask's */ },
    StartRecurring { /* Event::StartRecurring's */ },
    Index { owner: Token, scopes: List<notes::Scope>, most: u32 },   // notes::Event::Index's
    Recall { owner: Token, by: notes::Recall, page: u32 },           // notes::Event::Recall's
}
pub enum Out {
    /* Numbered, Start, Refused */
    ProjectMade { project: u32 },                       // H, Request::ProjectMade
    Drained,                                            // H
    Restarting { wait: Duration },                      // H
    BriefFailed { task: u64, failure: brief::GatherFailure },  // N
    RestoreRefused,                                     // N
    Workers(Box<[WorkerSetting]>),                      // N, Ask::Workers
    Providers(Box<[ProviderSetting]>),                  // N, Ask::Providers
    Catalogue { models: Box<[CatalogueModel]> },        // N, Ask::Catalogue
    RecipesMoved { /* Now::RecipesMoved's */ },         // N
    ChartersRefused { /* Now::ProjectChartersRefused's */ },   // N
    Acted { to: ReplyTo, outcome: people::Outcome },    // H, Held::Acted
    Indexed { /* Now::NotesIndexed's */ },              // N
    Recalled { /* Now::NotesRecalled's */ },            // N
    NotesRefused { /* Now::NotesRefused's */ },         // N
}
```

`Held::NotesWritten` and `Held::NotesDeleted` have no maker and go with no case.

## 4. The hosts' port's other half

```rust
// jig-domain-core-vocabulary: engine::host
pub enum Assemble {
    Claimed(Box<Claimed>),                              // H, Held::Claimed
    Answer { to: ReplyTo, key: CallKey, part: CallPart },  // H, Held::CallAnswer
    Read { /* Now::Read's */ },                         // N
    Effect { to: ReplyTo, key: CallKey, part: CallPart },  // N, Now::EffectAnswer
    Refused { /* Now::SettledCallRefused's */ },        // N
    NoteBusy { to: ReplyTo, key: CallKey },             // N
    Dropped { task: u64 },                              // N, Now::DropAssignment
}
pub enum Hosting {
    /* Assembled, Answered, Rendered, Asked */
    Act { act: Box<ops::Act>, carrying: Option<Carrying>, models: Box<[Box<[u8]>]> },  // a run's, made by the root
    Read { reader: reads::Reader, read: reads::Read },  // a run's, made by the root
    Decided { to: ReplyTo, key: CallKey, part: CallPart },  // Event::NamedAnswer
    Subscribe { /* Event::SubscribeTopic's */ },
}
pub enum In { /* Hello, Up, Call, Ask, Ended, Mismatch, Lost */ Guides { run: Token, attempt: Token, guides: Box<[Guide]> } }
```

`Timer` gains `Answers`, an effect's answer deadlines on the wall (`Event::EffectDeadline`), always due under either `Admit`.

## 5. The core's wrappers and continuations

- **Inside the core,** while its vocabulary stays (peers.md, 7), a record that moved into a port is carried whole by one wrapper per peer and mark: `Event::Party(party::In)` and `Event::Application(application::In)` (`Event::Account` already wraps); `Held::Party(party::Out)`, `Now::Party(party::Out)`, `Held::Application(application::Out)`, `Now::Application(application::Out)`, `Held::Hosting(host::Assemble)` and `Now::Hosting(host::Assemble)` (`Now::Account` already wraps). The engine unwraps each into its port: `Held::Party(out)` is `Out::Held(Peer::Party(out))`, and so on. The core builds the port's record where it built today's case, and the old case goes.
- **A case goes** from `Event`, `Ask`, `Held` and `Now` once its record is a port's, or nothing makes it. One the core or the engine still makes for itself (`Event::Act`, `Read`, `Tasks`, `Fleet`, `People`, `RunInput`, `EffectStart` and the like) stays for section 6.
- **A public read's wait:** the engine keeps the read under a `Resume` of its own range, apart from the start's (from 1) and the hosts' (`1 << 63` and up), and makes today's `PublicDurable` from it when it comes back.

## 6. The changes

| Change | What it moves |
|---|---|
| parties (25617) | section 2, the clients' component and temper's service decoding into `party::In`, and a public read's wait (5) |
| application (25618) | section 3 |
| accounts (25619) | `In::Account` and `Peer::Account` |
| hosting (25620) | section 4's `Assemble`, `Hosting::Act`, `Read`, `Decided`, `Subscribe`, `host::In::Guides`, `Timer::Answers`, and the test root's scripted run text as a host's pieces |
| connectors (25621) | peers.md, 5's first point: `Marked`, `EffectStart`, `ProjectionSettled`, `Waits`, `WakeProcedure`, `Notice` as `In::Connector` |
| connector operations | peers.md, 5's second point, its cases written here when it is cut |
| pass-through gone | `In::Core`, `Out::Core` and the rest of the old vocabulary into `jig-domain-core` (peers.md, 7), after every other |

Each change moves every root, protocol layer, kit and test that makes or reads what it moves, and leaves the rest to the change that owns it.

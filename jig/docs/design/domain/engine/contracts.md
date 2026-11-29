# Decoded at the edge: the changes' contracts

2026-11-29. The shapes the changes of goal 19170 (`temper/docs/design/draft/jig-domain-api.execution.md`, J12) share while they run (`temper/docs/design/draft/design-economy.md`, 4.3). They bind as `decoding.md` does; the lasting design cites none of them, and the goal's last change deletes this document once the code holds them.

## 1. The hosts' port

In `jig-domain-core-vocabulary`'s `engine::host` (`vocabulary.md`, 2.7). `Connector` is `jig_domain_contract::Connector`; `SettledAnswer`, `SettledCall`, `NamedAction` and `Delegate` are the core vocabulary's own.

```rust
pub enum In {
    Hello { worker: u32, hello: link::Hello },
    Up(link::LinkUp),       // every LinkUp but Call (2), Ask (5), Answer and JobAnswer (4)
    Call(Box<Call>),        // 2
    Ask(Box<Ask>),          // 5
    Ended(Box<Ended>),      // 4; Receipted and Answer go
    Mismatch,
    Lost,
}

pub enum Hosting {
    Assembled(Assembled),
    Answered { to: ReplyTo, answer: Option<SettledCall> },
    Rendered { to: ReplyTo, key: CallKey, call: SettledCall },                       // 6
    Asked { channel: Channel, run: Token, attempt: Token, number: u64, answer: link::AskAnswer }, // 5
}
```

`Down::Answer`, `Down::Dropped` and `Ending` go with 4. Every other case of `In`, `Hosting` and `Down` stays as it is.

## 2. A call

```rust
pub struct Call {
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,     // the call's name as the run wrote it, within fleet.call_name_bytes
    pub tool: Box<[u8]>,     // the tool's name, as its answer names it
    pub writes: bool,
    pub deadline: Duration,  // as the run gave it (LinkUp::Call's)
    pub decoded: Decoded,
}

pub enum Decoded {
    /// jig's own tool, decoded by jig-protocol-tools.
    Action { completion: u32, position: u32, action: NamedAction },
    Delegate { completion: u32, position: u32, batch: Box<[Delegate]> },
    /// A connector's or the application's request, kept by the root under `owner`.
    Staged { completion: u32, position: u32, connector: Connector, owner: Token },
    /// Answered at decode: an error, or a tool the protocol layer answers itself.
    Answered(SettledAnswer),
}
```

- **The key** is `CallKey { task: run, attempt, completion, position }`, its completion and position as `jig_protocol_charter::call_key` decodes the name; a name that does not decode is `Answered`, an error.
- **After the fleet admits it,** `Action` and `Delegate` are routed as `Event::NamedAction` and `Event::Delegate` are, with the fleet's reply; `Answered` is relayed as `Hosting::Answered` is; `Staged` is taken up (3).
- **Not admitted:** answered from the envelope as `decoding.md`, 2 says, a staged call's part forgotten (3).
- **Gone:** `Now::Call`, and the engine's call routes kept by a call's name.

## 3. Taking up and forgetting

In `jig_domain_contract::requests::Ask`, beside `Decide`, `Drop` and `PartAnswered`:

```rust
/// Operation that ends later: take up the admitted call kept under `owner`;
/// answered through the hosts' port, or by the work it makes, as a decoded call was.
Call { owner: Token, to: ReplyTo, key: CallKey, deadline: Wall },
/// Operation that ends later: take up the admitted ask kept under `owner`;
/// answered by `Hosting::Asked`.
Asked { owner: Token, channel: Token, run: Token, attempt: Token, number: u64 },
```

- `deadline` is the step's wall plus the envelope's deadline.
- **Forgotten** by the existing `requests::Ask::Drop { owner }`, in the step that brought the envelope, for a staged call or ask the fleet did not admit.
- **Asked of the connector the envelope names,** in the step that brought the envelope; neither is a judgement.

## 4. An answer

```rust
pub struct Ended {
    pub run: Token,
    pub attempt: Token,
    pub answer: Answer,
    /// The application's reading: a finished run's outcome as its result codec read it,
    /// or its own reading of the ending (temper's failed review); None: the engine reads it.
    pub end: Option<tasks::End>,
    pub saved: Option<Box<[tasks::SavedResource]>>,
    pub invalid_saved: bool,
    /// The application's parts past their bounds: read as an invalid failure, as a receipt's `invalid` was.
    pub invalid: bool,
    /// The application's part, kept by the root under its token for this connector.
    pub part: Option<(Connector, Token)>,
}

pub enum Answer {
    Run(Box<link::RunAnswer>),
    Job(Box<link::JobEnding>),
}
```

In `jig_domain_contract::resources::Ask`:

```rust
/// Notification: the fleet handed on the answer of `task`'s `attempt`; keep what its part says the run left.
Left { task: u64, attempt: u64, part: Token },
/// Notification: the fleet dropped the answer kept under `part`; forget it.
Forget { part: Token },
```

- Each `part` is told exactly once, `Left` or `Forget`; a stray's, when its adoption hands it on or the fleet drops it.
- **Gone:** `In::Receipted`, `In::Answer`, `Down::Answer`, `Down::Dropped`, `Ending`; the core's `Event::AnswerPayload` and `Event::RefusedPayload`, `PayloadRefusal`; and each root's reading of a fenced answer (temper's `WorkerRequest::ReadResult`, `ops`'s and the test root's `ReadResult`).

## 5. An ask

```rust
pub struct Ask {
    pub run: Token,
    pub attempt: Token,
    pub number: u64,
    pub decoded: Asked,
}

pub enum Asked {
    Staged { connector: Connector, owner: Token },
    Answered(link::AskAnswer),
}
```

- **After the fleet admits it,** `Answered` is sent as `LinkDown::Asked`, and `Staged` is taken up (3); not admitted, it is refused as before and a staged one forgotten.
- **Gone:** `Now::Ask`, and each root's building of `fleet::Event::Asked`: its answer is `Hosting::Asked`.

## 6. A settled call's bytes

- `Hosting::Rendered` replaces `Event::SettledCall`: the bytes the protocol layer rendered for a recorded call, kept in its record by `runs::conversation::settle`, refused as `Now::SettledCallRefused` is today.
- The engine relays a settled answer itself once its commit is durable, by its own continuation (`Peer::Resume`); `Held::SettledCall` goes. `Held::CallAnswer` stays.

## 7. Inside the engine

No root names these; they are listed so that the changes that remove them agree.

- **Turns, parts, messages:** `Event::TurnPayload`, `AcceptedTurn` and `PartPayload`; `HostWork`'s `TurnPayload`, `AcceptedTurn`, `PartPayload`, and its `DropPayload` and `RefusedPayload` for a turn or a part; `PayloadRefusal::Turn`; the hosts' module's table for turns, parts and inbox words.
- **Calls:** the hosts' module's relayed answers kept by token, and its call routes by name (2).
- **Answers:** the rest of the table, its receipts, and `HostWork`'s `AnswerPayload`, `DropPayload` and `RefusedPayload` (4).

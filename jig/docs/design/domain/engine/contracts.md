# The hosts' port: contracts

The shapes goal 19169's changes share while they move every host onto the engine's hosts' port
(`vocabulary.md`, 2.7) and the engine's own slots onto a worker of its process (`fleet.md`, 1),
and that no other area reads (`temper/docs/design/draft/design-economy.md`, 4.3). No lasting
document cites it; the goal's last change deletes it.

## 1. The port's values

```rust
// jig-domain-core-vocabulary: engine::host, re-exported along the same path by jig-domain-core
// The link's values are jig-domain-link's (Hello, LinkUp, LinkDown, Ending, JobEnding, JobKind, Grant).

pub struct Channel(pub Token);           // the workers' channel's name for a link

pub enum In {                            // In::Host(channel, ..)
    Hello { worker: u32, hello: link::Hello },  // the worker's position, as the channel accepted it
    Up(link::LinkUp),                    // what the host said; a root keeps its application's
                                         // own (temper's guides) and gives the rest
    Receipted {                          // an answer or job answer the root keeps parts beside
        up: link::LinkUp,                // LinkUp::Answer or LinkUp::JobAnswer
        receipt: Token,                  // the root's own token, echoed by Down::Answer or Dropped
        invalid: bool,                   // its parts past their bounds: the fleet reads it Failed
    },
    Mismatch,                            // what the engine said could not be sent in the agreed layouts
    Lost,
    Answer {                             // the root's reading of Down::Answer, by its payload
        payload: Token,
        end: tasks::End,
        saved: Option<Box<[tasks::SavedResource]>>,
        invalid_saved: bool,
    },
}

pub enum Hosting {                       // In::Hosting(..), always taken
    Assembled(Assembled),                // Held::Claimed, put together by the root's assemble
    Answered { to: ReplyTo, answer: Option<SettledCall> },  // a relayed call's answer; none: busy
}

pub enum Assembled {
    Run { assignment: Box<Assignment>, workstream: u64, kinds: fleet::Kinds, version: fleet::Version },
    Job(Box<Job>),
}

pub struct Job {                         // a job assembled for the engine's hosts' port
    pub task: u64,
    pub attempt: u64,
    pub workstream: u64,
    pub kind: link::JobKind,
    pub spec: Box<[u8]>,
    pub deadline: Duration,
    pub result: u32,                     // its contract's result bound
    pub grants: Box<[link::Grant]>,
    pub workspace: Option<Box<[u8]>>,    // the application's encoded items, none when it needs none
}

pub enum Down {                          // Peer::Host(channel, ..), held or now as the core marks it
    Link(link::LinkDown),                // never Assign, AssignJob, Message or Relayed: those are below
    Assign(Box<Assignment>),             // the assembled run, for the protocol layer to encode
    AssignJob(Box<Job>),
    Message { run: Token, attempt: Token, word: tasks::Word },
    Relayed { run: Token, attempt: Token, call: Box<[u8]>, answer: Option<SettledCall> },  // none: busy
    TurnBusy { run: Token, attempt: Token, turn: u32 },
    PartBusy { run: Token, attempt: Token, part: u32 },
    Refuse { hello: Option<fleet::HelloRefused> },
    Answer { payload: Token, run: Token, attempt: Token, ending: Ending, end: Option<tasks::End>,
             receipt: Option<Token> },   // now: the engine's reading, none for a finished run
    Dropped { receipt: Token },          // now: a receipted answer forgot, never handed out
}

pub enum Ending { Run(Box<link::Ending>), Job(Box<link::JobEnding>) }   // as the host said it

// jig-domain-core-vocabulary: engine
pub enum In { /* vocabulary.md, 2.6's */ Host(host::Channel, host::In), Hosting(host::Hosting) }
pub enum Peer { /* vocabulary.md, 2.6's */ Host(host::Channel, host::Down) }
```

- `Assignment` is the core's (`jig-domain-core-vocabulary`'s `Assignment`); `SettledCall`,
  `tasks::Word`, `tasks::End` and
  `tasks::SavedResource` are the core's values as they are.
- `Down::Answer`'s `end` is the engine hosts' module's reading of the ending. It is `None`
  for a finished run, whose outcome bytes are in its `link::Ending`. A root that judges
  nothing gives `end` back as it came, or the result its protocol layer read, with
  `saved: None` and `invalid_saved: false`.
- **A receipt** is for a root that keeps parts beside an answer (temper's pushed heads and saved
  resources) and must know when to forget them. `Receipted` is taken as `Up` would take its
  answer, but that with `invalid` the fleet reads it `Failed { turned: None }`, as temper's root
  marks it before the fleet today. Each receipt is answered once, now: by the fenced
  `Down::Answer` carrying it, or by `Dropped` wherever the engine forgets that answer otherwise
  (the fleet's drop of a duplicate or a stale one, a refusal, a link's loss). A `Receipted`
  carrying anything but an answer is taken as `Up`, and `Dropped` said at once. `Up`'s answers
  carry `receipt: None`; a root that keeps nothing beside its answers sends no receipt.
  Decided by the goal's coordinator, 2026-11-29, answering change 23631: temper's parts cannot be
  matched by run and attempt alone, since the fleet keeps one answer per attempt and drops later
  ones without a word.
- The engine's hosts' module routes a host's live pieces (`LinkUp::Piece`) to the core and
  counts those it drops.

## 2. The engine's host routing

- **Always active:** host deliveries leave as `Peer::Host`, and a held relay is released as
  `Peer::Resume`. The engine's hosts' module processes the core's queued host work and its
  payload hand-outs without taking them to a root.
- **Kept, sized from the engine's limits:** claimed runs and jobs by `tasks.tasks`; payloads
  by `fleet.turns` and `fleet.attempts`; call routes and links uncapped.
- **Stays with the root, by `Out::Core` as today:** `Held::Claimed` (answered by
  `Hosting::Assembled`), `Held::SettledCall` (answered by `Hosting::Answered` once the root has
  done what it does with it), `Now::Call` (a call to decode), `Now::Ask` (an application's ask),
  and `Now::DropAssignment`, which tells a root to forget what it keeps beside a run that never
  started; the engine forgets its own copy itself. `Now::RequestRefused` carries a refusal
  with no retained host payload (such as temper's forge follow refused at admission).
- **Bytes:** the bodies the engine keeps for hosts count in `Core::transcript_bytes`.

## 3. The engine's own worker

```rust
// jig-domain-core-vocabulary: Config, beside workers_in_process
pub own_worker: Option<u32>,   // the engine's own worker, by its number; none: the engine runs no agents
```

- The fleet builds no host at construction and reserves no channel. A hello at the position of
  `own_worker` (its number less one), on whatever channel it came, admits the engine's kind of
  host, `HostKind::Engine`, at the smallest of `fleet.engine_slots`, the worker's places and the
  hello's slots. Every other hello is a worker's, as today.
- With no own worker named, no hello is the engine's. A hello at the own worker's position while
  `fleet.engine_slots` is 0 is refused as a hello at a position with no worker is, `Position`.
- The own worker's setting is one of the application's default workers, with no digest
  (`workers.md`, 3), accepted even where the engine's other workers dial in.
- Its link's loss is a worker's loss (`fleet.md`, 2). Its kind keeps what the engine's slots
  keep today: the charters that may run on it, no program source, and its runs settled at the
  engine's stop and start (`restart.md`, 5).

## 4. What each root does

- **Gives the engine** each link's input as `In::Host`, a claimed run once assembled and a relayed
  call's answer as `In::Hosting`, and `Down::Answer`'s reading back as `In::Host`'s `Answer`.
- **Routes** `Peer::Host` to its protocol layer: `Link`, `TurnBusy`, `PartBusy` and `Refuse` to
  the workers' channel; `Assign`, `AssignJob`, `Message` and `Relayed` to be encoded; `Answer`
  to its reading, and `Dropped` to forget what it kept by that receipt.
- **Keeps** its own tokens and continuations (its read calls, its topic calls) in its own state.

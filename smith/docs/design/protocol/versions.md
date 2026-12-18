Contract: the versions of smith's wire and stored formats, and how they cross builds; hosts that keep or convert smith's records across releases (jig's engine and store, smith's local host) depend on it.

# Versions

Every format is pre-release: it changes with smith, with no obligation
to an older reader or writer. Each has one version at a time.

## One version per format

- **Each format carries its own version:** the channel, the charter with
  its result, turns and transcripts, the event stream, and what the local
  host keeps in files. A format of a schema keeps its version, its layout
  named by its fingerprint; smith reads and writes its own layouts alone,
  and what converts between builds is its host's. Any other format has
  one version at a time, and no older version is read.
- **Frozen at the header.** Each of smith's wires has its version frozen
  at its schema's header, its layout its text's fingerprint, and its
  crate keeps no old text and no patch:

  | Family | Version | Schema |
  |---|---|---|
  | `smith-channel` | 14 | `smith/crates/smith-channel/schema/channel-v14.schema` |
  | `smith-pieces` | 1 | `smith/crates/smith-channel/schema/pieces-v1.schema` |
  | `smith-charter` | 5 | `smith/crates/smith-charter/schema/charter-v5.schema` |
  | `smith-transcript` | 8 | `smith/crates/smith-transcript/schema/transcript-v8.schema` |
  | `smith-local-store` | 1 | `smith/crates/smith-local-protocol/schema/local-store-v1.schema` |

  The event stream, which has no schema file, is version 4
  ([events.md](events.md)).
- **A landing that changes a wire's layout** makes the change in its
  current text alone and moves no version. Each crate says what it speaks
  in a module `wire`: `FAMILY`, `VERSION` and `layout()`, its current
  text's family fingerprint. Every writer and reader that names a version
  names `wire::VERSION`: `Charter::FORMAT_VERSION`, `Turn::FORMAT_VERSION`,
  `smith_domain_session::record::VERSION` and the prefixes
  `decode_charter` and `decode_transcript` check are it or derived from
  it, so the version is its schema's header and its constant alone.

## Crossing builds

- **The charter and turns cross builds by layout:** a host that speaks
  to agents of several builds (jig's engine) converts a charter down and
  its result up, and turns both ways, between its layouts and its
  agent's, by plans derived from both texts, never the agent. A host's
  store reads the turns it keeps by their layout, from the texts its
  registry holds; stored turns keep the layouts they were written at,
  converted as they are read ([transcript.md](transcript.md)).
- **The pieces a host keeps are a wire of their own,** `smith-pieces`: a
  call's name (`CallName`) and a delivery's evidence (`DeliveryReply` and
  what it reaches), declared in `smith-channel`'s crate as a second
  family, laid out as `smith-channel`'s declarations of the same names,
  which a focused test holds. A host that keeps them across its agents'
  builds (jig's engine) states `smith-pieces` at its workers' opening in
  place of `smith-channel`, so a change of the channel's other records
  leaves its workers speaking to it. The engine keeps a delivery's
  evidence as bytes without its layout, so `smith-pieces` is never
  converted: the engine refuses a worker whose layout of it is not its
  own, so a change of its layout is met by draining the workers of the
  build before. Its module `smith_channel::pieces::wire` says what it
  speaks.

## A reader refuses any other version

Each in its own terms:

- **The channel** is versioned whole: its frames, its kinds and its
  records. Each side's opening says the version it speaks; with none in
  common, the channel ends before a run starts. This wire is per-build: a
  spawning host pins its agent's program and configuration for its
  lifetime and adopts no older agents, so both halves move together and
  share one layout, and no bridge, plan or previous text is needed
  ([channel.md](channel.md)). A consumer permitting independently
  upgraded agents would need a compatibility contract first.
- **The charter** carries its own version, since the party that writes
  it may not be the host: jig's engine writes charters that its workers
  carry unread. A charter in another version makes the start invalid.
  The run's result is written in its charter's version, so the charter's
  writer reads what it asked for ([charter.md](charter.md)).
- **Turns and transcripts** carry their own version, since a host keeps
  them and a later agent resumes from them. A transcript in another
  version fails the run as transient, and its host starts afresh. A host
  that keeps turns converts an older layout's turn to the current one as
  it reads it, so a reader is handed one layout.
- **The event stream** carries its version on every record, and a reader
  refuses a stream in another ([events.md](events.md)).

## A build says which it speaks

`smith check` prints each format's version, and the event stream's header
carries them, so a mismatch shows before a run.

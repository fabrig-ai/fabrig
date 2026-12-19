Contract: a framed channel's wire as `skein-channel` speaks it: its frames, its own messages, its opening and what each side may send when; every peer of an application built on it, of this build or another (smith's host and agent, jig's engine and workers), depends on it.

# Framed channels: the wire

A framed channel joins two peers over a stream, for the application protocols that services built on skein design for themselves. An application gives it a schema, as data (its magic, its one version and its kinds), and codecs for its bodies. This document keeps what a peer reads; the machine that speaks it, its entry points, limits and terminal, are [the net map](README.md)'s and its code's.

## Frames

```
offset  size  field
0       2     kind     u16, big-endian
2       2     flags    u16, zero in every version so far
4       4     length   u32, big-endian: the body's length, header excluded
8       ...   body
```

- **The header is the channel's own,** the same in every version of every application, so that a peer of another version is read far enough to be refused. It changes only with skein's channel, for every application at once.
- **Flags must be zero** unless a feature agreed at the opening gives them a meaning; a header with flags set is a framing error.
- **Kinds come in two ranges:**
  - **`0x0001`–`0x00ff` are the channel's own** (below), with the same meaning in every application and every version.
  - **`0x0100`–`0xffff` are the application's.** Each kind belongs to one direction: from the initiator, or from the responder.
- **Bodies** are the application's records, encoded by its codecs. The channel reads a body as bytes and hands it up whole.
- **Every length is checked before anything is set aside for it.**

## The schema

What an application gives each side, as data:

- **its magic:** four bytes naming the application's protocol;
- **its version:** one number, frozen. A channel's bodies are a wire, whose version is frozen and whose layouts are named by fingerprint ([the codec's map](../data/codec/README.md)), so the channel compares no version: a peer at another layout of the bodies is its owner's to judge and convert (accepting with the peer's table, below);
- **its kinds:** for each kind, its direction and the largest body this side takes or may send of it, from the owner's limits.

A schema in which a kind appears twice, or an application kind lies in the channel's own range, is refused when the machine is made, as is one whose kind this side sends has a largest frame that does not fit its output cap. A kind this side receives is bounded by its largest body, which its terms state, and is never held to the output cap.

## The channel's messages

| Kind | Name | Body |
|---|---|---|
| `0x0001` | `Open` | magic, 4 bytes; lowest version `u16`; highest version `u16`; features `u16`; credential, bytes |
| `0x0002` | `Accept` | version `u16`; features `u16` |
| `0x0003` | `Refuse` | reason `u16`; text, bytes |
| `0x0004` | `Terms` | a list of (kind `u16`, largest body `u32`) |
| `0x0005` | `Ping` | nothing |
| `0x0006` | `Unsupported` | kind `u16` |

- **Layouts are the channel's own,** the same for every application and every version, so an opening between any two builds ends in an answer both read. Bytes and lists are a `u32` length, then their contents, all integers big-endian. A body with bytes left over, or too short for its fields, is a framing error.
- **The versions' fields keep their places:** an initiator writes its one version as both `lowest` and `highest`, and a responder its own in `Accept`; neither side reads them. So a peer of a build that still compares ranges, offered its own frozen version, finds it in common.
- **Features** are the channel's own extensions, such as a meaning for the header's flags. `Open` offers them, and `Accept` names those taken. None are defined, so both are zero today, and an `Open` or `Accept` with features set is a framing error.
- **A credential** is opaque to the channel, at most the receiving side's credential limit; a longer one is a framing error.
- **A refusal's text** is for operators, at most 256 bytes, so a refusal stays small and fixed in size. A refusal for framing carries no text.
- **Reasons** `1` to `255` are the channel's:
  - `1`, *version*: no version in common, sent by builds that compared ranges, and read as it came;
  - `2`, *limits*: the peer's terms do not suit this side;
  - `3`, *framing*: the peer broke the framing, including a wrong magic.

  Reasons from `256` are the application's, named in its own design. A reason the reader does not know is reported as it came.

## The opening

```
initiator                                    responder
Open { magic, version, version, features, credential }  ───►
                     ◄───  Accept { version, features }, then Terms
                     ◄───  or Refuse { reason, text }
Terms                                           ───►
(each owner hears ready, with the peer's terms)
```

- **The responder checks `Open`:** its magic. A wrong magic is refused with *framing*. The versions' fields are read past, not judged.
- **Otherwise the responder's owner decides.** It hears of the opening, with the credential. It accepts, or refuses with a reason of its own: the credential is unknown, or it is busy. The initiator takes the responder's `Accept` whatever version it names.
- **Accepting with the peer's table.** A responder's owner may accept with a kinds' table of its own making, in place of its schema's: the table of a peer whose layout of the application's bodies differs, so that frames cross at the peer's layout and the owner converts them. It is checked as a schema's kinds are, and kept for the channel's life: its terms, its sends' and receipts' checks and their bounds are that table's. A table that fails the check is refused with *limits*, its text `the responder's table: WHY`.
- **Terms list the kinds a side receives:** the largest body it takes of each, at most its schema's. The responder sends its terms right after `Accept`, and the initiator answers with its own. Terms that name a kind the reader does not send, or a kind twice, are a framing error.
- **Ready.** Each side is ready once it has the peer's terms and has sent its own.
- **Judging the peer's terms is the owner's.** The channel only applies them, refusing at the entrance a frame the peer does not take. An owner that wants a mismatch to show at the opening, rather than on the first large frame, refuses with *limits*, naming the kind in the text. A peer may still refuse after this side is ready.
- **The opening's deadline** is the owner's.

## Which frames, when

- **`Open`** is the initiator's first frame. `Accept` and `Refuse` are the responder's answer to it.
- **`Terms`** come once from each side, as above.
- **`Ping`** may come from either side once `Open` has crossed. It has no answer.
- **`Refuse`** may come from either side at any time.
- **`Unsupported`, and the application's kinds,** come only after the sender has sent its terms.
- **Anything else is a framing error:**
  - `Open`, `Accept` or `Terms` after they were due;
  - an application kind before then;
  - kind `0x0000`, or an unknown kind in the channel's own range;
  - a known application kind from the wrong direction, or longer than this side's terms take.

## Reading and writing

- **Unknown kinds are skipped.** An application kind the kinds in use do not have, with a length within the reader's skip bound, is read and dropped, and answered with `Unsupported` naming it; past the skip bound it is a framing error. A peer that keeps to the terms never sends such a kind.
- **A frame is checked at the sender's entrance:** a kind not the sender's to send, one the peer did not list in its terms, or one larger than the peer takes is never sent.
- **The channel's own frames have room of their own,** beyond the output cap: one `Refuse`, one `Unsupported` and one `Ping`. At most one `Ping` waits at a time; a ping asked for while one waits is dropped.
- **Writing never waits for reading.** On one socket both happen at once; with a stream each way, each happens on its own stream, and either may fail or end while the other goes on.

## Refusing and finishing

Either owner may refuse at any time, with a reason, and the channel refuses on a framing error. A refusal stops reading, drops the frames queued, queues the `Refuse` in its own room, and finishes.

Finishing is the owner's last word: nothing more is sent after it, and the output stream is finished once what is queued has gone.

- **With a stream each way,** reading goes on until the peer ends or the owner closes; a write stream that fails leaves reading going, so a peer that exited after its last word is still read to the end.
- **Over one stream,** the channel finishes once the read in flight is answered, or has crossed the end, and reads nothing after it.

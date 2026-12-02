# Decoded at the edge

2026-11-29. What a host's traffic is when it reaches the engine: the engine's protocol layer decodes a run's calls, its asks and its answers as they arrive, the engine fences what was decoded, and every path disposes of it. It carries `temper/docs/design/draft/jig-domain-api.md`, 8 and 14.2. The hosts' port it crosses is `vocabulary.md`, 2.7; the fleet that fences is `fleet.md`.

## 1. What the protocol layer decodes

- **On the way in, all of it** (`skein/docs/foundation/programming-model.md`, 4). The engine's protocol layer, the code between the workers' channel and the root (temper's engine service, the test service, and the stands of `ops`'s and the core kit's worlds), decodes each record a host sends as it arrives, before the root steps the engine with it: a run's call, by its name, its tool and its input; an application's ask, by its bytes; and an answer, by its outcome and the application's parts beside it. A turn and a saved part arrive as the channel decodes them, their summaries with their bodies as bytes the engine keeps and never reads (`../../README.md`, 9).
- **By the decoders written beside the schemas,** as before: a call's name by `jig_protocol_charter::call_key`; jig's tools by `jig-protocol-tools`; an application's tools and asks by its own codecs, chosen by the contract the call names where the application versions its tools (temper's do); a finished run's outcome by `jig_protocol_charter::result` or the application's own result codec (`../../protocol/channel/owners.md`, 1.1 and 1.3).
- **Within today's bounds.** The protocol layer decodes and allocates nothing past the bounds that bind a call: its name within `fleet.call_name_bytes`, its tool one the charter declared under the contract it names, its input within the application's input bound (temper's `HostInput::CAPACITY`, `jig-protocol-tools`' limits), an ask within the hub's `application_ask_bytes`, an outcome within the wire's ceilings.
- **What does not decode arrives as its failure,** a value, and is refused as before: a call as its error answer, rendered with the words it has today and deciding nothing; an ask as refused; an outcome as an invalid end; saved state that does not translate as invalid saved state; application parts past their bounds as an invalid answer.
- **What it reads of the root, it reads as the record arrives,** where it read it when the root asked: temper's models, catalogue and readable repositories for a call, and for a change's finished run the resource its parts pushed. A stale record's reading is fenced out with it (2).

## 2. Fencing follows decoding

- **The engine fences what was decoded** (`temper/docs/design/draft/jig-domain-api.md`, 14.2), with the bounds that fenced it before decoding: the fleet admits a call only from its task's live attempt, claimed on the channel it came on and not a job's, its name within its bound, with a place among `fleet.calls`; an ask from a run's or a job's live attempt there; an answer, a turn and a part as `fleet.md` says. Only the order changes.
- **A call the fleet does not admit is answered as before,** at its own name, from its envelope (3): from an attempt not live there, or with its name past its bound, unavailable; beyond `fleet.calls`, or while the engine stops (`restart.md`, 5), busy. An ask not admitted is refused.
- **A stale attempt's call costs its decoding,** and nothing goes from the engine to the protocol layer and back before it is fenced.

## 3. A call

- **What a call decodes to,** one of three:
  - **jig's own tool,** where the protocol layer's decoder makes jig's vocabulary (`jig-protocol-tools`, or an application's own decoder for a tool of jig's whose translation reads nothing of its root's state): an operation or a read (`../operations.md`, 2 and 4), with its key's completion and position. The engine makes the operation the run's act once the fleet admits the call (`../operations.md`, 1): checked against the attempt's current proof, and a call asked again answered from its record before anything runs.
  - **a staged call,** whose request is a connector's or the application's: a connector's effect or read, an application's own tool, and each call of jig's tools whose translation reads the application's own state. It is in two parts: its envelope to the engine, and its typed request kept inert under a token by the root, for the connector the envelope names.
  - **an answer given at decode:** the error of a call that does not decode, or the answer of a tool the protocol layer answers itself (temper's `read_docs`), relayed once the fleet admits the call.
- **The envelope** names the run and the attempt, the call's name and tool, whether it writes, the deadline the run gave it, its key's completion and position, the input as the run wrote it, and for a staged call its connector and token. The engine names the run's current call by the input as it starts running the call, and keeps none of it past that step (`views.md`, 6). The fleet keeps what binds the call, its attempt, name and whether it writes, until it is answered.
- **A staged call, admitted, is taken up** by its connector through its `requests` capability (`../connectors.md`, 2), with the call's reply, key and deadline. The connector, or the root for it, then does what it did with a decoded call before: describes an effect and has it kept (`../connectors-effects.md`, 1.4), serves a read under authority's grant, decides an application's tool, or gives the engine the run's act or read it translated (`../operations.md`, 1), a call asked again answered from its record first.
- **Every path disposes of what it decoded.** A staged call's fate is settled in the step that brings its envelope: taken up, or, when the fleet does not admit it, forgotten by its token through the same capability. What a protocol layer keeps to render a call's answer (its name and tool) it forgets when the call's answer leaves, whichever path answered it. A call its run withdraws on the worker (`../hosts/hub.md`, 2) reaches the engine as any other, or not at all.

## 4. An application's ask

- **An ask decodes as a call does:** answered at decode (refused, or answered by the protocol layer itself), or staged under a token for its connector.
- **Fenced, then taken up:** the fleet fences it (2); a staged ask not admitted is forgotten, and one admitted is taken up by its connector through its `requests` capability, with its channel, run, attempt and number. The connector answers it through the hosts' port, and the fleet checks the attempt again as the answer goes (`fleet.md`, 3).

## 5. An answer

- **Decoded as it arrives:** its summary as the channel decodes it (spend, the last message read, the messages refused, its turns), its ending typed, a finished run's outcome read into its end by the application's result codec, and what the run saved, as saved resources, from the application's parts.
- **The application's reading, decoded with it.** Where an application reads a run's end by its own parts or state, as temper's forge reads a review that could not judge as a failed review (`temper/docs/design/domain/forge/change/gates.md`, 1), its protocol layer gives that end with the answer; the engine reads every other ending itself, as before (`../hosts/hub.md`, 3). No answer is handed out to be read.
- **An answer it can't read says why.** Every invalid end the engine makes for an answer that names no contract kind is `End::FailedWithReason { class: Invalid, reason }`, never a bare `End::Failed(Invalid)`, its reason words that say why, UTF-8 cut at a character's edge to `REASON_BYTES` (128), as every activation reason is (`../tasks/lifecycle-holds.md`, 1). An application's result codec that can't decode or translate an outcome gives its own error's words (temper's `temper/docs/design/protocol/llm.md`, 5). The engine's own, from what fenced the answer: `its answer's parts are past their bounds`; `it ended with no end its application read`, an `Ended` answer its application gave no end; `its saved state does not translate`; `it read a message it was never offered`, its last message read past the run's proof or a refusal naming 0 or one past what was offered; `its result is past the batch's bytes`. So the attempt's end keeps them (`../tasks/lifecycle.md`, 12.1) and its readers show them (`../../protocol/client/wire.md`, 1). Why: on 2026-12-01 an attempt ended "its result couldn't be read", which said nothing of which of these it was.
- **The application's part:** what the engine does not read of an answer (what the run left, a preparation's evidence, a failure's details for its diagnostics) is the application's, kept inert under a token by the root for the connector it names. Once the fleet hands the answer on, that connector is told, through its `resources` capability, and keeps what the run left; when the fleet drops the answer (stale, crossed, a duplicate, a busy offer's), it is told to forget it. A stray's answer kept for its adoption keeps its part until then, its link lost or not.

## 6. What the engine keeps

- **No payload table.** What a host sent travels as the value it was decoded to: the fleet holds a turn's, a part's and an answer's value while it fences it, and a stray's until its adoption hands it on or drops it; the core takes a body into its write in the decision that admits it. A message to relay travels with its continuation, and a relayed answer with its route. Nothing is kept under a token for the core to take back, and the hand-outs that did that go.
- **Its bytes counted:** each value's bytes count among the bytes the engine holds (`Core::transcript_bytes`) for as long as it holds them.
- **Room:** a turn or a part beyond the fleet's room (`fleet.turns`) is answered busy, and its host sends it again; an answer, a relayed answer and a message always have room, one per attempt or relay in flight.

## 7. A settled call's bytes

- **Rendered once, kept in its record.** The protocol layer renders a call's answer once, and the bytes come back as an input of the hosts' port; the engine keeps them in the call's record (`../../protocol/store/records.md`, 1) and, once the commit that saves them is durable, relays them to the host itself. A call asked again, across a redeploy too, gets the bytes it was first given.
- **Asked of the root as before:** the core's answer to render leaves as it does today, its refusal read in the operations' one shape (`../operations.md`, 5).

## 8. Charters' sizes, at configuration

An application that assembles its charters with `jig-protocol-charter` checks, at its start and wherever its charters' settings are applied (changed or restored), that each charter it may assemble fits the room its hosts give a charter: its fixed parts' encoded size under its policy, with its brief's budget (`skein/docs/foundation/programming-model.md`, 6.3), not the sum of every field's ceiling. It refuses the start, or the settings, as it refuses an invalid value there; so an assembled charter always encodes, and no assignment fails for its size. temper checks its own the same way (`temper/docs/design/domain/agent/room.md`, 4). No root checks an assembled charter before a claim.

## 9. Why

- **Decoding before fencing:** structure is decoded on the way in (`skein/docs/foundation/programming-model.md`, 4), so nothing goes from the domain to the protocol layer and back mid-decision. Its price is decoding a stale attempt's call, which the fence then drops.
- **Two parts:** the engine's vocabulary can't name a connector's or an application's request, and siblings share no types (`skein/docs/foundation/programming-model.md`, 4.5); the token is the one name both see (4.2).
- **`requests` takes a staged call up and forgets it,** since an application's own requests are decided by the connector they name through it (`temper/docs/design/draft/jig-domain-api.md`, 5.3), and it already forgets a prepared request. Turned down: an `effects` notification to forget a staged call's part (the draft's 6.3), since a staged call is no effect until its connector describes it, and one way to forget every staged call is one concept fewer.
- **jig's tools decoded at the edge where their translation reads nothing of the root's state.** A tool an application translates with its own state (a batch naming its connectors' tools, a settings set with the application's values, a person's read gathering its connectors' parts) stays staged as the application's call, and its root makes the run's act or read, since the protocol layer reads only what arrives with the record (1).
- **No payload table:** the value the fleet fences is the one decoded, and a token pointing into a table is a second name for it.
- **The application's reading of an answer decoded, not judged:** it needs only what the protocol layer reads as the answer arrives, so the engine asks nothing of a connector in an answer's decision but to keep or forget its part. Turned down: a judgement asked after fencing, an ask in every answer's decision for one application's rule.

## 10. Later

- **A connector's call as its own capability's:** a connector's effect or read described by its own capability once taken up, and the core's named answers, an application's decision of its own tool, gone as an input a root makes.
- **A connector keeping its staged part itself,** rather than its root, once its calls are operations.

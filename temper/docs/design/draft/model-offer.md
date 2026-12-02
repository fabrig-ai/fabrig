# A charter's room, whatever the catalogue holds

Draft, 2026-12-02, from a session with the user that afternoon. Trimming dev.fabrig.ai's overlay of the goal charter was refused because fabrig's `goal.md` would no longer fit a goal's first message, and the cause was the charter's `rest`: with it, the first message must have room for every model the deployment holds. The user: "this seems brittle, if the list of available model grows this has unexpected impact on the ability to change charters", and chose to list only a run's own models in its first message, the rest read when needed. How a run is offered models, so that the room a charter leaves its words never depends on the deployment's catalogue.

## 1. In one page

- **The first message names only the charter's own models** (section 3): its main model and the alternatives it names, with their records, as a charter without `rest` does today.
- **`rest` keeps its meaning, read on demand** (3.2): a run whose charter takes the rest may still give a sub-agent any model the deployment offers. It finds them with a read, and the host gives a model's record when a sub-agent is started on it.
- **The room no longer moves with the catalogue** (section 4): a charter's room counts its named models alone, so adding, changing or withdrawing a model never refuses a settings change, a landing of a project's charters, or an engine's start on a charter's words.
- **No figure moves:** the count of models a charter names, the bounds on a model's record and the checks on a sub-agent's choice stay as they are.

## 2. Today

- **A charter's models** are its named choices and, with `rest`, every other eligible model in number order, within `settings.alternatives` and `run_bytes` (jig's `jig/docs/design/domain/engine/settings-catalogue.md`, section 1, *A charter's models are names, resolved*). A run carries each one's record, and smith offers them to its sub-agents by name: "It runs on the run's main LLM, or pick from: ..." (smith's `smith/docs/design/domain/run.md`, 5.3; `smith/docs/design/protocol/charter.md`, section 2).
- **The room is judged as runs carry it** (`../domain/agent/room.md`, 4.1 and 4.3): the fixed part counts every model the resolution names, at its widest record, so each model a deployment adds takes room from every charter with `rest`, up to `settings.alternatives`. A settings change, a model's among them, that would leave a project's charter files too little is refused, and so is a landing of them (`../protocol/temper-dir.md`, 8.1; `../domain/agent/room.md`, 4.6).
- **What happened on 2026-12-02:** dev's charter 5, the goal charter, without its overlay's `rest` false would offer its sub-agents the deployment's whole catalogue, about forty models, and leave fabrig's `.temper/charters/goal.md` 25,060 bytes on a first wake, where it takes 28,947. The trim was refused, naming fabrig's `.temper/`. The overlay keeps `rest` false for that reason alone.

## 3. The offer

### 3.1 In the first message

- **Named models only:** a run carries its main model and the alternatives its charter names, each record as today, and smith's sub-agent offer names them as today.
- **With `rest`,** the offer adds one fixed line saying that any model the deployment offers may be given too, and how to list them (3.2). The line's words are fixed, so its bytes are the same whatever the catalogue holds.

### 3.2 The rest, read when needed

- **A read lists them:** the models the run's charter may offer beyond its named ones, each by name with its efforts, its speeds and its prices, in number order, a page at a time within a read's bound. A run with no `rest` is not offered the read.
- **A sub-agent on one of them:** the run names the model, as it names a named one today. The host resolves it at that call, as jig resolves a charter's models (eligible, not withdrawn, at the effort and speed asked or the model's own), and gives smith its record for that child. A model no longer offered, or one the run's budget or limits can't take, is refused at the call with words naming the model and why, and the run goes on.
- **Bounded as one model:** the record a call brings is one model's, counted where a child's start is counted (smith's `smith/docs/design/protocol/limits.md`, section 2.2, `conversations` and `charter_models`), so the most a run holds at once doesn't grow with the catalogue either.

## 4. The room

- **Counted on named models alone:** the fixed part (`../domain/agent/room.md`, 4.3) counts the main model and the named alternatives at their records, the fixed `rest` line where the charter takes the rest, and the read's declaration where it is offered. No catalogue model beyond the named ones enters it.
- **So the entrances stop judging the catalogue for words:** a model's change still meets the checks a model's record meets, but no longer the project's charter files through `rest`, and a landing of `.temper/charters/` is judged against the same room whatever the deployment's catalogue holds.
- **dev.fabrig.ai's charter 5** may then drop `rest` false where the user wants its goals to offer every model; nothing in fabrig's words needs it any more.

## 5. Upgrades

- **A new read and a changed offer:** a worker of the build before this one is sent the charter as today, its named models and, with `rest`, the rest as resolved today, so that a run it hosts offers what it offered; a run on a new worker reads the rest. No stored setting changes form.
- **The room's figures move once,** at the redeploy that carries this: charters with `rest` gain room, none loses it.

## 6. What it changes elsewhere

- jig's `jig/docs/design/domain/engine/settings-catalogue.md`, section 1: a charter's resolution for a run names its named choices; the rest are resolved at a sub-agent's call.
- `../domain/agent/room.md`, 4.1, 4.3 and 4.6: the fixed part without the catalogue.
- smith's `smith/docs/design/domain/run.md`, 5.3, and `smith/docs/design/protocol/charter.md`, section 2: the offer's fixed line, and a child's model given by the host at its start.
- The read, wherever 7 settles it, with its declaration.

## 7. Open questions

- **Where the read lives.** Recommended: a host read beside the run's other reads of its own task, answered from the run's resolution, so that smith needs no catalogue of its own and the read sees exactly what a call would admit. The other choice is a smith tool over a list the host sends at the start, which brings the list back into the first message.

## 8. Later

- **A cap on a model record's own size,** so that one long-named model with many speeds can't shrink every charter's room either.
- **Considered and not chosen:** a fixed budget for the model list, cut to fit, which keeps words' room steady but still sends a long list a run mostly ignores.

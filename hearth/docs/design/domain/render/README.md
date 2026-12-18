# Render

## Purpose

Render turns a revision of an IaC repository and a target into a spec, and two revisions into a rendered diff: what a change's reviewers read, and what the builder builds from. The client runs it in its own process for `hearth render` and `hearth diff`; the builder runs it for a build. The format it reads is [the format's map](../../protocol/format/README.md).

## Ideas

- **A pure function:** a spec depends on the revision and the target alone, exports included: no secrets, machine, clock or network. Any hearth renders any target in milliseconds, so nothing of a spec is kept but its digests, and a builder renders again when it needs one.
- **The revision through git:** a tool behind a protocol machine: the commit, one listing, then the blobs render needs, every size bounded before a byte is read. git runs by its path with its environment given whole, so no user's configuration changes what it prints.
- **The pipeline:** decode, compose and merge, validate, exports, conditions, files, collisions, assemble. Decoding runs once per revision, and blobs are kept by object id, so a diff's second side decodes only what changed; the rest runs per target, and a target holds no other target's settings past their use.
- **A spec is parts with digests:** output parts (packages, software, config) chain into layer keys; slot parts (data, secrets, boot) make a new slot of the same output; live and exports enter no key; meta names the target. Each part is a canonical record and its digest ([`spec.md`](spec.md)).
- **Resolution:** the packages part's sources, request, variant and apt options make a resolution key; `mmdebstrap --simulate`, unprivileged, turns it into a closure, its `Inst` lines matched in the domain to the `Packages` stanzas apt verified. The closure and its indices are a record of the store, found by the key.
- **The rendered diff:** per target and per part, typed, with the hunks of changed files and the lowest layer each target must rebuild. Secrets show names, never values.
- **Errors are values:** each with a kind, a class (configuration: the revision must change; operational: the same revision may succeed later), its place in the revision, target and task. Render collects every independent error, and a fault gives one error where render stops reading.
- **What would fail later fails here:** a path, key, unit or line that a build, the activator or the boot would refuse, render refuses first, at its line.

## Invariants

- One revision renders to the same digests in every world, whatever the order and chunking of what arrives; reordering a JSON object, reformatting it or editing a `_note` changes no digest.
- A change touches only the targets whose spec digest differs: a setting no export reads changes its own target alone, and exports never leave their environment.
- Every path of a target has one task; users, groups and the like agree across tasks or collide; ids and subordinate ranges never overlap. A collision names both tasks in name order.
- Every owner of persisted data (a data path, a secret, an identity file, a download) has a fixed id, since the packages layer is rebuilt from scratch.
- A key's closure, once recorded, does not change on that builder; the packages key takes the closure's digest, so a key never names two installed sets.
- Render never resolves of its own accord: an unknown resolution is needed, and the spec says so; `--resolve` resolves, one at a time, and a failed resolution stops no other.
- Every amount is bounded by a configured limit, and a render holds at most one of each; static and rendered files go to the store's cache by digest and are never held whole.
- A target asked that does not render always has an error printed for it, its own or the revision's.
- Every request to the protocol layer gets one terminal event, and each order the machines keep rests on state and a test, never on a queue's room.

## Edges

- **Reads** the format ([map](../../protocol/format/README.md)); git and mmdebstrap through their protocol machines; the store's resolution records and its cache ([store](../store/README.md)).
- **Read by** the client, which prints specs, diffs and errors as text and JSON ([client](../../client/README.md)); the builder, which builds from a spec's parts and keys ([build](../build/README.md)); the store, whose layers are named by the keys.
- **Depends on** skein's lib and hearth's lib alone in the domain; the protocol layer decodes JSON and templates into render's types, so the domain never parses.

## Decisions

- **Step code parses its own templates:** no serde and no template engine in step code. MiniJinja 2 is a dev-dependency only, pinned to an exact version, the oracle generated templates must match byte for byte in the render world (`tests/render`), with each purposeful difference listed.
- **Flat instruction sequences, not trees:** expressions are postfix operations with forward jumps, templates a flat instruction list, merging an explicit stack, since step code has no recursion ([programming model](../../../../../skein/docs/foundation/programming-model.md)).
- **The variant follows placement, never a task:** os chose it two ways, which disagreed.
- **A download is its digest:** its URL is a fetch hint outside the digest, so a mirror rebuilds nothing.
- **The domain matches `Inst` lines to stanzas,** not the protocol layer: matching is a decision, and decisions are the domain's.
- **Chrootless simulate for resolution:** it needs no subordinate ids; unshare stays the fallback if conformance finds the modes diverge.
- **Hunks come from `git diff --no-index`** over the two cached files: step code computes no text diff.
- **Specs are never stored:** rendering again is cheaper than keeping them in step with the code.

## In the code

- `hearth-domain-render`: `Render`, its `step` and `resume`; `parts`, `keys`, `resolution`, `diff`, `limits::Limits`.
- `hearth-domain-render-vocabulary`: the values others name, `parts::Spec`, `keys::Keys`, `diff`, `errors::Error`.
- `hearth-protocol-config` (strict JSON to typed documents and declarations), `hearth-protocol-template` (template and expression text to instructions), `hearth-protocol-git`, `hearth-protocol-mmdebstrap`.
- Worlds `hearth/tests/render` (goldens, laws, properties, oracle) and `hearth/tests/template`; kit `hearth/testing/hearth-test-render`; goldens in `hearth-test-fixtures`, rewritten by `HEARTH_BLESS=1`, which still fails.

## Contracts

- [`spec.md`](spec.md): the spec's part records, digests and keys, and the resolution record.

## Open questions

- A decompressor for the indices, needed only if an apt keeps them compressed.
- An `Inst` line with several origins, to verify against recordings.
- Chrootless or unshare for resolution, until conformance compares both modes' closures.
- Asked and not built: [`unbuilt.md`](unbuilt.md).

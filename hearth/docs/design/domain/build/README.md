# Building outputs

## Purpose

Turns a rendered spec into an output: a chain of layers in the store, each made by steps from
the one beneath. It serves `hearth build`, which builds one target of a revision on a
developer's machine, and later the steward's builder on a machine. Today the keys, the plan
and the order of a layer's life are built, but no step has a runner and the binary's store
cannot yet stage a layer: a build with a layer to make fails. What was designed and not
built is in [`unbuilt.md`](unbuilt.md).

## Ideas

- **A recipe:** inputs to a chain of layers, the top one the output. The rootfs recipe is the
  one built; recipes are a closed set, each layer's steps fixed by the recipe, the spec's
  parts giving only the data.
- **Three layers:** packages on the empty layer, software on packages, config on software.
  Packages holds the bootstrapped system, software the placed downloads and what each
  `software.sh` made, config the users, the file tree, tmpfiles' paths, preset links and what
  each `customize.sh` made. An empty part still makes its layer, so every output has three.
- **A layer's key:** the hash of its kind, the key beneath it and its part's digest; the
  packages layer's names the resolution's closure digest in place of a key beneath. A key
  names inputs, never how the layer was made.
- **The plan:** data, the layers above the highest one whose key the store has published,
  bottom-up, each with its steps. A published config key is the output and builds nothing; a
  config change builds config alone on the published software layer.
- **A step:** one of a closed set (fetch, bootstrap, verify; fetch, place, software; users,
  files, tmpfiles, presets, customize), run in the layer's writable copy, ending in exactly
  one outcome.
- **A layer's life:** stage (a writable snapshot of its parent), run its steps in order, seal
  (walk, freeze, record, publish); on a failure past staging, discard.
- **Nothing unique, nothing secret:** an output carries no machine identity, secret, trace
  of its builder or build noise, so it can be shared between machines and peers; identity
  and secrets are written at prepare.

## Invariants

- One build at a time, and one request of it in flight: a store question, a step or a seal.
- The store is asked top-down, config first; the first key found published ends the asking.
- Layers are built bottom-up, each staged from its parent's key; a layer is sealed only after
  its last step.
- A failed layer publishes nothing: its staging copy is discarded and the layers beneath stay
  published. A refused stage needs no discard; a refused seal is discarded.
- A failure names a step of the failed layer and why: the step unavailable, the step failed,
  the stage refused (named by its first step) or the seal refused (by its last).
- Packages are made from scratch: the plan's `How` has no other value yet.
- The same spec gives the same keys, so a second build of a published spec builds nothing.

## Edges

- **Render** ([map](../render/README.md)) gives the spec and the resolution: the build starts
  only once the target's resolution key is the one resolved, and takes the closure digest and
  the three parts' digests, nothing more of the spec.
- **The store** ([map](../store/README.md)) answers whether a key is published, and stages,
  seals and discards layers; a layer's record names its parent and inputs. In the binary its
  layer operations and the tree helper are still unavailable, so a real build stages nothing.
- **The protocol layer** runs steps; today it answers each one unavailable.
- **The client** ([map](../../client/README.md)) prints a build's report: each of the three
  layers with its key and whether it was found or is to build, then the failure's step and why.
- **The steward** is to hand its builder a pass's jobs one at a time.

## Decisions

- Three layers by key, shared between targets: a config change costs seconds, a snapshot bump
  rebuilds packages alone; os's per-target snapshots are gone.
- "config", not "etc": the layer writes users, `/usr/local`, unit links and more.
- Every output has three layers even when a part is empty: keys stay uniform, at the cost of a
  snapshot and a walk.
- Packages fetched by SHA-256 from the resolution, then installed offline from a local
  repository by mmdebstrap inside hearth's sandbox: no proxy or host trace enters the output,
  and resolution's verified indices are reused.
- The target's own tools make the config layer, pivoted into it: the target's systemd version
  decides, not the builder's; os ran the host's with `--root`.
- Reconcile from the previous packages layer by default, with periodic scratch builds to
  bound its history: designed, not built; scratch alone today.
- Each step runs in a sandbox of its own namespaces, with no network but the fetch's: an
  mmdebstrap chroot doesn't contain code nobody reviewed.
- Tools are protocol machines, an argument vector down and typed events up, tested against
  recordings of real runs; the domain never sees a tool's text.
- Reproducibility is deferred: it is trust, not function. Kept from day one so it can be
  retrofitted: outputs are named by tree digests that leave mtimes out, hold nothing unique
  or secret, and are trusted per plane.
- Artifacts (a command's outputs from a build environment, sources and declared inputs) are
  the second recipe, on the same machinery: keys, fetch, sandboxes, tree helper, records,
  pins. Not built. A build environment is a target with no host: its output is only a
  sandbox's root, never an nspawn container.

## In the code

- `hearth-domain-build`: `Build` and `step`, the build's machine; `plan::plan`, `Plan`,
  `Step` and `How`; `keys::keys`, `Keys` and `Layer`; its vocabulary's `Why`.
- `hearth-domain-builder`: the `Build` call and the `building` routes, from render's spec to
  the build domain, the store and the client's report.
- `hearth-protocol-builder`: runs the root's requests; a step's `Run` is answered unavailable.
- `hearth-domain-store`'s staging: stage, seal and discard of a layer.
- `hearth-protocol-accounts`: the bounded decoder of `/etc/passwd`, `group`, `shadow` and
  `gshadow` that the scan and the activator are to read password fields with; no step uses it
  yet.
- `hearth-protocol-mmdebstrap` and `hearth-protocol-git` serve render's resolution and
  listing today; the build-mode mmdebstrap vector is not built.
- Worlds: `hearth/tests/builder` drives the build domain over a seeded store and a fake tree
  helper with stand-in digests; `hearth/tests/mmdebstrap` is resolution's.

The rules for step code are skein's
([`programming-model.md`](../../../../../skein/docs/foundation/programming-model.md)).

## Contracts

None yet. The sandboxes' confinement becomes one when they are built.

## Open questions

- The unbuilt design and its open decisions, one line each: [`unbuilt.md`](unbuilt.md).

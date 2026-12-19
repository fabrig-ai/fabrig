Contract: temper's versions beside jig's and smith's, and the forms a deployment keeps across builds; older stores, workers and clients of other builds, and each build's upgrade, depend on it.

# temper's versions

jig's rules hold (jig's `protocol/README.md`, section 7): one version,
frozen, a layout named by its fingerprint, and a reader that converts
another layout by a plan or refuses it by name. The wires between
temper's parts, and what their opening states,
are `wires.md`'s. jig's versions
(its channel's, its store's format and families', its clients' per
owner) and smith's (its charter's, transcript's and result's) are as
jig's `protocol/README.md`, section 7 and smith's `protocol/README.md`,
section 8 give them. temper's sit beside them:

| Version | Owner | Covers | Checked |
|---|---|---|---|
| `temper-worker-wire` | `temper-protocol-worker-wire` | temper's parts: the workspace items, the saved-work branch, the work, the preparation, a job's spec; a git identity's value | the worker's credential at the link's opening: another layout is refused as *wires* (channel.md, section 3; wires.md, section 4) |
| `temper-host-tools` | `temper-engine-smith` | the host tools a charter offers: names, effects, inputs | its kept text, by the gate (wires.md, section 7) |
| `STORE_VERSION` | `temper-protocol-store` | temper's families | at the store's opening: a store written by another refuses to open (store-versions.md, section 1) |
| `CLIENT_VERSION` | `temper-client-protocol-wire` | the forge's client family's records | per owner, as jig's: the engine serves exactly its own, and `temper-box open`, from the same binary, speaks it (`../client/forge/records.md`); frozen, its layout compared at the hello (wires.md, section 9) |
| keys' markers | the forge connector | the keys temper writes into forge bodies | the key's version, its first byte; the marker has none of its own (forge/README.md, section 3) |
| configuration | none | — | unknown members refuse the start (configuration/README.md, section 2) |

- **The store's floor is dev.fabrig.ai's settled store** (`floor.md`, 1
  and 2). Registered families convert at read through the registry;
  defaults, former names and written jobs change them without a patch,
  version move or map walk. Formats outside the registry are fixed at
  their versions (`floor.md`, 6). The wires' and clients' versions are
  frozen too: a change of layout moves none (wires.md, sections 3 and 9).
- **Both channel components are given temper's wire,** its `Spoken`
  statement and the roots its parts hold, when they are made; neither
  knows what it covers, and the engine's converts each part by its
  plans (wires.md, sections 4 and 6).
- **The store keeps the wires** the last start spoke (jig's
  `protocol/store/records.md`, 3, `Wires`): temper's shell hands jig's store
  every wire of `temper_engine_service::wires()`, jig's and smith's beside
  temper's, so the next binary's rehearsal can say whether the workers
  may stay (wires.md, section 10).
- **What a deployment keeps.** The floor (`floor.md`) bounds the stores
  a build opens. Registered layouts come from the store's registry;
  fixed forms and small files have their own readers and tests:

  - **Identities survive every upgrade:** the deployment's id, which
    names its branches and its keys' markers on the forge; the
    installation's id; every number the domains give (tasks, attempts,
    messages, sources, accounts, issued program names), so that none
    is given twice; and the commit position, which an upgrade carries
    on through ordinary commits. A worker holds no authoritative state:
    what it acknowledged is in the engine or on the forge.
  - **The forges' secrets from a schema:** temper's family
    `temper-secrets` (`temper-protocol-records`, `schema/secrets-v1.schema`),
    a versioned record per row of jig's secrets' store under temper's tag
    (credentials.md, 2.1): an enum of records, one per item (the three
    tokens and the webhook's secret each a `secret N`; the user and the
    app's id `u64`s, big-endian as every schema's; the app's slug a
    `text N`; its key a `secret N` holding its DER; the accepted
    installations a list; the origin its kind and address). The
    owner set names the family, `map: Secrets`, its keys temper's
    numbers below 2^63 (jig's `protocol/store/secrets.md`). A pasted
    bundle is a carried value, jig's from 2^63 up, kept only until the
    request that carries it is used (credentials.md, 2.2): its form is
    `temper-secrets`' `Pasted`, versioned, and one of another version is
    refused by name and pasted again, never patched.
  - **temper's store says what it holds** (store-versions.md, section 1): a
    retained refusal `holds jig-store-people Refusal`; each list of
    answers' items, comments, reviews, statuses, remarks and files its
    `pieces`; each list of raw names (a branch's segments, protection
    contexts, labels, branch names) a declared item type and its
    `pieces`, converted at read through the registry.
  - **An effect's key is an identity, never patched:** kept as written,
    in the store and in the forge's markers, compared byte for byte.
    Its first byte is its version (skein's `forge/client-effects.md`, 1.1);
    the connector reads the versions the floor's stores hold,
    and a purpose's tag keeps its meaning for good, a new meaning taking
    a new tag (forge/README.md, section 3). The marker's wrapper and the bot's
    marker are fixed forms.
  - **Small files:** the forge's setup
    `state`, versioned JSON, is read in its supported versions
    and written in the current at its next write; the
    preparation writes it before the engine starts, so it follows the
    forge's own upgrade, whose going back is its dump (setup/owned.md, 3).
    The worker's secret and digest (hex digits and a newline), the
    scripted model's key, the forge's sign-in client secret (setup/owned-sign-in.md,
    1), the box's group files and started markers (setup/box.md, 1) and the admin token's
    handover are fixed forms, never versioned: a change is a new file
    name, read beside the old one for as long as a release may find it.
    The engine writes no small file before its start's wires are durable
    (jig's `protocol/store/records.md`, 3), so going back finds the engine's
    as they were; the preparation's `state` and an owned Forgejo's data
    are the forge's, and going back past a preparation that migrated it
    needs its dump.
  - **The bytes' pin is skein's `every`** (`skein/docs/design/data/codec/golden.md`,
    1). Each schema's drift compares its records with the committed code;
    round trips, fuzzing and memory tests build their values,
    without family golden files or generated tests. Fixed forms and the
    key's frame and marker keep their own byte tests.

  Outside it: what an external program reads (Forgejo's and the
  runner's files, which their own upgrade carries), the fake backends'
  sandbox, logs, caches and worker roots.
- **Owner sets, the golden store and the gate** are `floor.md`'s:
  the four owners' current families, value types, jobs, frame histories
  and explicit levels (3); a once-kept floor deployment that opens and
  serves, and its floorless refusal (5); registered-family changes
  without patches, and the gate on wires and fixed formats (6). Still
  open: a delivery's evidence with its kept form (jig's
  `protocol/store/README.md`, section 11).

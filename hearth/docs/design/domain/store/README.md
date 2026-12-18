# The store

## Purpose

The builder's store: everything a builder keeps between calls, on the
machine's own filesystem. It holds layers (a machine's outputs, one
read-only btrfs subvolume each, with their records and tree files),
resolutions, a cache of files by SHA-256 and the scratch of work in
flight. It serves the builder, which finds, stages, seals and discards
layers in it, and render, which finds and keeps resolutions and enters
cache files.

## Ideas

- **One encoding, one hash.** Every digest is `H(tag, values)`: SHA-256
  over a typed, length-prefixed canonical encoding whose first values are
  `hearth/1` and the tag. A change to the encoding or to hearth's fixed
  build choices changes `hearth/1` and every key: a rebuild, never a
  migration.
- **Keys are cumulative and name what was asked.** packages, software and
  config are each `H` of the key below and their part's digest; the
  packages key takes the digest of the closure a resolution gave, not of
  what was asked. A key names the inputs; the tree digest records what
  was built.
- **A tree digest is what a tree is, as the namespace sees it:** paths,
  kinds, permission bits, namespace ids, four families of attributes,
  contents, link targets and hard links. No times, no inode numbers.
- **A layer's life:** a writable snapshot of its parent as
  `<key>.staging`, changed by build steps, walked, frozen, recorded, and
  published by a rename within `layers/`, since a frozen layer's root is
  not the builder's to move elsewhere. The store orders this chain, one
  request at a time; the btrfs operations under it are not built, so the
  builder's io refuses them.
- **What changed is found by a walk** against the parent's tree file,
  streamed in tree order: an entry whose path, inode number and change
  time match the parent's is unchanged and stays unread; the rest is read
  and hashed. A btrfs snapshot keeps inode numbers and change times.
- **The tree helper** does what the builder cannot: as root of a user
  namespace mapped onto the builder's subordinate range, it reads every
  file of a layer, and snapshots, freezes, empties and deletes layers,
  which btrfs allows only to the owner of a subvolume's root. Its
  requests are the store's typed `Helper` vocabulary and its walk is
  `hearth-domain-tree`; no helper process runs them yet.
- **Records sit beside what they describe,** in one framed format, each
  kind versioned, each written to a temporary name and renamed.
- **The filesystem is the only state.** At each start the builder takes
  the store's lock and its scan rebuilds the in-memory index from the
  records, settling what a crash left. No kv store.
- **A store without layers** holds only resolutions and the cache, on
  any filesystem; everything in it can be made again.

## Invariants

- Every name beneath the store's top is a digest with a suffix for its
  kind, but a cache file being written; a name of no known shape is not
  hearth's, reported once and left alone.
- A published layer is never changed; its record's key recomputes from
  its kind, parent and inputs, or the layer is not indexed.
- A resolution's key recomputes from its inputs and its digest from its
  closure, or its record is deleted.
- A cache file is durable under its digest before its record is written;
  a file entering again keeps its first record. A file with no record is
  deleted at startup and never counts against the cache's limit.
- A tree file is in place before its layer's record, and the record
  before the publishing rename.
- One builder holds the store's lock at a time; a second waits for it.
- A store past one of its limits (layers, resolutions, cache files), or
  whose upkeep failed, holds no index and answers every request with an
  error of kind `store`; nothing is evicted to make room.
- A builder of another uid than the recorded one refuses the store.
- One layer is staged at a time: a second stage is refused, not queued.

## Edges

- **Render** (`hearth-domain-render`) makes resolution inputs and part
  digests, finds and keeps resolutions, and enters cache files: kept
  indices, blobs streamed from git, rendered files.
- **Build** (`hearth-domain-build`) computes the layer keys and asks
  through the builder (`hearth-domain-builder`) whether a key is
  published, then stages, seals or discards it.
- **skein** gives the file io (its `Store`, `Lock`, directory pages), the
  encoding's SHA-256 and the step-machine shape.
- **Later readers:** the activator, to check what it places; the
  steward, for pins and its own records; peers, for change sets. None
  reads the store yet.

## Decisions

- Records on disk, not a kv store: nothing to disagree with the disk.
- Canonical encoding hashed as written, without a copy; decoding is a
  protocol machine's, so domains parse nothing.
- Unchanged by path, inode and change time, rather than
  `btrfs subvolume find-new`, which needs root.
- Staging and trash live in `layers/`: a rename across directories needs
  write permission on the directory moved, which a frozen layer refuses.
- The cache and staging share the store's subvolume, so a local
  repository is hard links to cache files.
- A change set, not btrfs send and receive, moves layers between
  machines: both need root.
- The scan pages each directory, so a store of any size opens in bounded
  memory.
- No eviction to make room: a full store refuses; collection is to come.
- The builder's subordinate range starts at 262144, 65536 ids long:
  clear of systemd-nspawn's automatic range and the fleet's containers'.
- A layer is made durable (`syncfs`) before its record, as the freeze's
  last step, so no record names a layer a power cut lost.

## In the code

- `hearth-lib`: the canonical `Encoder` and `H`, and tree paths.
- `hearth-protocol-tree`: the record frame and each kind's codec
  (`store`, `layer`, `tree`, `resolution`, `cache_file`), the tree file's
  `Reader`, `TreeDigest` and `ChangesDigest`, and the configured `Limits`.
- `hearth-domain-store`: the `Store` step machine: lock, store record,
  the startup scan (`Scan`), the layer and resolution index, cache
  admission, and a layer's chain (`staging`), with its `vocabulary`.
- `hearth-domain-tree`: the walk, against a parent's tree file or with
  none, as the tree helper's domain.
- `hearth-protocol-builder`: the store's io adapter (`store`, `cache`,
  `store/names`), which tells each name's shape.
- Worlds: `hearth/tests/tree` walks generated trees against an oracle of
  the encoding; the builder world runs the store with a fake helper.

## Contracts

- [`digests.md`](digests.md): the canonical encoding, `H`, layer keys,
  the tree digest and the change set's digest.
- [`records.md`](records.md): the store's layout, the record frame, and
  the store, layer, tree file, resolution and cache file records.

## Open questions

- Whether `useradd -r -F -K SUB_UID_MIN=262144` makes the default
  subordinate range, or bootstrap keeps `usermod --add-subuids`.
- `FICLONE` in apply; depends on measuring copies of large files.
- How target records are collected once a target is no longer built.
- skein's SHA-256, or a tool, for hashing whole packages layers.
- Several `statx` in flight for the walk; depends on measuring it.
- Finishing an interrupted publish rather than deleting it.
- The defaults of pins and collection: N per target, the free-space
  floor, how long unused resolutions and cache files stay.
- Whether no-copy-on-write travels in a change set.
- A per-directory digest for cheap comparisons of subtrees between
  machines.
- How a layer recorded under older scan rules is scanned again.
- Whether a receiver ever checks a received key by building it.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).

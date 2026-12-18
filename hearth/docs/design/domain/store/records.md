Contract: the store's layout and the stored form of its records and tree files; old stores, and the previous and next releases of hearth over the same store, read them.

# The store's records

`hearth-protocol-tree` encodes and decodes every record and tree file
(`frame.rs`, `limits.rs`, `store.rs`, `layer.rs`, `tree.rs`,
`resolution.rs`, `cache_file.rs`); the domain gets typed values. The
values are [`digests.md`](digests.md)'s encoding. Where a name is the
store's, `hearth-protocol-builder`'s `store/names.rs` tells its shape.

## The layout

Layout 1, as `store.record` names it:

```
<store>/                           a directory of the builder's own, 0700
├── store.record                   the store's own record
├── resolutions/<key>.record       a resolution, by its key
├── cache/<sha256>                 bytes by content: downloads, kept indices, render's blobs and rendered files; never modified
├── cache/<sha256>.record          where they came from
├── cache/<64 hex>.tmp             a file being written, whose digest is known at its end: renamed to <sha256>
├── staging/<key>/                 scratch of work in flight: a resolution being made, by its key; emptied at startup
├── layers/<key>                   a published layer
├── layers/<key>.record            its record
├── layers/<key>.tree              its tree file
├── layers/<key>.staging           a layer being built
├── layers/<key>.trash             a layer being deleted
├── layers/<key>.tree.tmp          a tree file being written
├── layers/<key>.changes           a change set to apply
└── <record>.skein-<16 hex>        beside a record: skein's `Store` replacing it
```

- **Every name beneath the top is a digest,** 64 lowercase hex digits,
  then a suffix for its kind; nothing is named by a target, a path or a
  time. A cache file being written is the exception: its 64 hex digits
  are random, drawn from the builder's generator.
- **The top's names are fixed:** those above, `store.record`'s
  temporary, and `targets`, `state`, `artifacts`, `sources`, `caches`,
  `repo` and `credentials`, which this release writes nothing into. A
  name of no known shape is not hearth's: the startup scan reports it and
  leaves it alone.
- **Directories are 0700; records and cache files 0644,** all the
  builder's. The builder runs with the umask 022, and skein's `Store`
  makes a file `0o666` less it, with no mode of its own: the store's
  directories keep everyone else out.

## The frame

```
magic      8 bytes   "hearth\0r"
kind       u16 BE    1 store, 2 layer, 3 tree, 4 resolution, 5 cache file
version    u16 BE    the kind's format, from 1
reserved   u32       zero
length     u64 BE    the body's length, checked against the kind's bound first
body       a map of named fields; for a tree file, a sequence of items
```

Kinds 6 to 9 are kept for target, state, ring and artifact records,
which no release writes yet. Every kind is at version 1.

**Bounds.** Each kind's bound on its body, and the limits within it, are
configured ([`programming-model.md`](../../../../../skein/docs/foundation/programming-model.md)),
with these defaults:

| Kind | Body | Within it |
|---|---|---|
| 1 store | 4 KiB | — |
| 2 layer | 1 MiB | 4,096 digests in `placed`, 256 `tools`, 64 steps in `costs`; a tool's name or version of 256 bytes |
| 3 tree | 1 GiB | an item of 4,718,592 bytes; 8 kernels in `boot`, a kernel's version of 255 bytes; an attribute's name, a map key in an entry, of 255 bytes; 64 attributes an entry, a value of 65,536 bytes, a link's target of 4,096 |
| 4 resolution | 4 MiB | 8,192 packages in a closure, 8 source lines, 16 indices a line; a URI, a path or a filename of 4,096 bytes; a suite, a component, a name, a version, an architecture or a tool's version of 256; 8,256 items in the four inputs together |
| 5 cache file | 8 KiB | a URI or a path of 4,096 bytes; a git object id of 64 |

A body past its bound, or a field past its limit, is a record of a
version the builder cannot read (below). A resolution whose record
would pass its bound or a field's limit is one the store declines to
write: it depends on the inputs alone, a configuration error.

- **The decoders' own bounds,** which no valid record reaches, hold
  for every kind: nesting 8 deep, a field's name of 64 bytes. A tree
  file's decoder takes map keys of 255 bytes, since an entry's
  attributes are a map keyed by their names.
- **Field shapes,** for every kind: a count is a `u64`, a time a `u64`
  of nanoseconds (wall time since the epoch, or a duration), a uuid 16
  bytes, an id a `u64` of at most 2³²−1.
- **A record that is not its version's** is one the builder cannot read:
  a reserved field that is not zero, a field its kind's version does not
  name, a field it requires missing, a value of another kind, a body
  whose length is not the header's, bytes after the value. A field a
  later release adds comes with a new version of its kind.

## The store's record

`store.record`, kind 1:

```
layout     uint                the layout's version, 1
made       uint                wall time in ns
range      map { base, count } the subordinate range its layers are owned by; absent in a store without layers
uid        uint                the builder's
```

The builder writes it when it finds none, or one it cannot read, or one
whose `layout` is not 1. A builder of another uid refuses to start, since
it would write files the recorded one cannot replace (`sudo hearth
render --store` on a developer's store): the store is not opened, and
the error names both uids. This release writes no `range`.

## A layer's record

`layers/<key>.record`, kind 2, small, read at startup:

```
key          digest                 the layer's key
kind         bytes                  empty | packages | software | config
parent       digest | none          the parent's key; none for the empty layer alone
inputs       map                    packages: { part, resolution }; software, config: { part }; empty: { }
tree         digest                 the tree digest
changes      digest                 the change set's digest
tree_file    list [ digest, uint ]  <key>.tree's SHA-256 and size
subvolume    map                    { parent_uuid: uuid | none, uuid }, as read after the snapshot
counts       map                    { bytes, deletes, entries, files, hashed, puts }
scan         digest                 the scan's rules it passed; absent for the empty layer
placed       list [ digest ]        software only: each download's SHA-256 it placed
tools        list                   list [ name, version ], bytes each, by name
costs        map                    by step name: { cpu, fetched, hashed, memory, wall, written }
made         map                    { at: wall time in ns, by: built; packages only: how: scratch | reconcile, base: key | none, depth: uint, line: wall time in ns }
```

`line` is the `at` of the last scratch build in the layer's line of
reconciles: its own `at` for a scratch build, its base's `line` for a
reconcile. It is recorded, not derived from the base chain.

`counts`: `entries` and `files` in the tree, `bytes` the files' sizes
summed, `puts` and `deletes` the change set's, `hashed` the bytes the
walk read. `costs`: per step (its name a map key of at most 64 bytes,
as `fetch`, `mmdebstrap`, `walk`), `wall` and `cpu` in ns, `memory` the peak in
bytes, and the bytes `fetched`, `written` and `hashed`. `tools` are in
strictly increasing order of their names. `placed` is present, maybe
empty, in a software layer's record alone; `how`, `base`, `depth` and
`line` in a packages layer's alone; `by` is `built`, the one value this
version reads.

The key recomputes from `kind`, `parent` and `inputs`
([`digests.md`](digests.md)), and the startup scan checks it: a
packages layer's parent is the empty key, and its key takes the
resolution's digest in the parent's place.

This release writes `tools` and `costs` empty, `placed` empty, a
packages layer as a scratch build, and a zero `scan` digest.

## A layer's tree file

`layers/<key>.tree`, kind 3, large, read to build a child or check a
layer. After the header, items, each `tag: u8`, `length: u32 BE`, then a
value:

```
tag 1  entry    list [ entry, local: list [ inode, ctime s, ctime ns, mtime s, mtime ns ] ]
tag 2  change   list [ op, path ]       a put's entry is the entry item just before it
tag 3  end      map { boot, changes, counts, key, parent_tree, tree }

boot             list, per kernel the layer holds, by version; empty for a container:
  version        the kernel's version, as in usr/lib/modules/<version>
  kernel         the content digest of boot/vmlinuz-<version>
  modules        the digest of usr/lib/modules/<version>'s subtree
  initramfs      the digest of the initramfs's inputs, not of its bytes
counts           as the layer record's
parent_tree      digest | none: none for a layer with no parent
```

- **`entry`** is the tree digest's ([`digests.md`](digests.md)), and
  `op` the change set's: 1 put, 2 delete.
- **In tree order;** every path of the layer has its entry item; a put's
  change item follows its path's entry item, and a delete's stands alone
  at its path. Both digests are computed from the items, and the end item
  must agree. The end item is the last, and the file ends with it.
- **The local index** (inode, change and modification times) sits beside
  each entry, outside the digest. It is this machine's.
- **The header is written last,** with the body's length, over the
  placeholder the walk began with. The file is never held whole: it is
  read item by item as a stream.
- **`boot`:** this release copies the parent's list unchanged and gives
  an empty list to a layer with no parent.
- **About 150 bytes an entry,** 15 MB for 100,000 entries (an
  estimate). A packages layer's change set is every entry; a config
  layer's, a few.

## A resolution's record

`resolutions/<key>.record`, kind 4. Render makes resolutions; the store
keeps them. What the packages layer needs from one:

```
key        digest   H("resolution", sources, request, variant, apt), over its inputs
inputs     map      { apt, request, sources, variant }: the key's values, as the packages part holds them;
                      the architecture is the sources'
sources    list     per source line: list [ uri, suite, components,
                      indices: list [ path, size, sha256 ] ]      kept in cache/: its InRelease first, as
                                                                  [ "InRelease", size, sha256 ], then each Packages
                                                                  file, decompressed, at the path and with the size
                                                                  and SHA-256 of its InRelease entry; each path
                                                                  relative to the suite's directory, dists/<suite>/
closure    list     per package, by name then architecture:
                      list [ name, architecture, version, source: uint, filename, size, sha256 ]
digest     digest   H("closure", list [ list [ name, architecture, version, sha256 ] … ])
made       map      { apt, at, costs: { fetched, took }, mmdebstrap }: `at`, wall time in ns when
                      recorded; apt's and mmdebstrap's versions, which this release writes empty;
                      `fetched`, the bytes apt reports fetching; `took`, the run's duration in ns
```

- **The key recomputes from `inputs`,** as a layer's from its record,
  **and the digest from `closure`;** the startup scan checks both, since
  it reads each resolution's record whole anyway, and a packages key
  built on a digest its closure does not give would name bytes it does
  not install. A record whose key or digest does not recompute is
  deleted.
- **`source`** is the index of the package's source line in `sources`.
- **Every byte the packages step installs is named by SHA-256 here:**
  each `.deb` by its `Packages` entry, each `Packages` file by its
  `InRelease` entry, each `InRelease` by the digest it had when apt
  checked its signature.
- **The indices are kept, not fetched again.** Debian publishes no
  uncompressed `Packages` file, so the digest an `InRelease` gives for
  one names nothing a mirror serves. Resolution moves each `InRelease`
  and each decompressed `Packages` file, as apt verified them, from its
  scratch directory, `staging/<resolution key>/`, into `cache/<sha256>`
  before the directory is removed: hashed as it is read for its stanzas,
  then renamed, with no copy.
- **The digest covers what is installed;** where it came from does not
  enter.

## A cache file's record

`cache/<sha256>.record`, kind 5:

```
sha256     digest   the file's SHA-256: its name
size       uint     its length in bytes
origin     map      where it first came from, one of:
                      { kind: "fetch", uri }                  fetched
                      { kind: "index", resolution: digest }   an index a resolution kept, by the resolution's key
                      { kind: "blob", oid: bytes }            a static file render streamed from git, by its object
                                                              id as git prints it, lowercase hex
                      { kind: "rendered", path: bytes }       a file render produced, by its template's path in the revision
at         uint     when it entered the cache: wall time in ns
took       uint     how long it took to enter, in ns: the fetch, the stream or the write
```

It is provenance and cost. A file that enters again, from another
origin, keeps its first record.

## Written by rename; versioned

- **Atomic:** a record is replaced whole by skein's `Store`: its
  temporary, `<name>.skein-<16 hex>`, written beside it, synced, renamed
  over `<name>`, the directory synced. A reader sees the old record or
  the new. A tree file is written as `<key>.tree.tmp` and renamed to
  `<key>.tree`.
- **Ordered:** a layer's tree file is in place before its record, and
  its record before the publishing rename of `<key>.staging` to `<key>`.
  The startup scan repairs any prefix.
- **A cache file is durable before its record.** It is written to
  `cache/<64 random hex>.tmp`, hashed as it is written, synced, and
  renamed to `cache/<sha256>`, in its own directory, so a reader never
  sees half a file under a digest; then `cache/` is synced and its
  record written. A file whose name is already present is not written
  again: its temporary is removed. An index a resolution keeps is
  synced where apt left it, renamed from its scratch directory into
  `cache/<sha256>`, and `cache/` synced, before its record. A cut
  anywhere leaves a temporary, or a file with no record, which the
  startup scan deletes.
- **Versioned per kind, across releases:** a release reads its own
  version of each kind and the previous one, and writes only versions
  the previous release can read. After a fall back, the older release
  reads what the newer one wrote.
- **An unknown version never stops the builder.** A `store.record` it
  cannot read is written again. A resolution it cannot read stays in
  place, unindexed, until a resolution of its key is made again over
  it. A layer record it cannot read, or whose key does not recompute,
  stays on disk, unindexed, and is reported among the scan's strays.
  Everything in the store but the layers can be made again: a
  resolution is resolved again, a cache file fetched or rendered again.

Contract: the spec's part records, digests and layer keys, and the resolution record; the store names layers by these keys and finds resolutions by their key, so every version that reads a store computes them alike.

# The spec and its resolution

The encoders in `hearth-domain-render`'s `parts` and `keys` modules are the exact form; this document keeps what each digest covers, and why. H and the canonical encoding are the store's ([store](../store/README.md)): one injective encoding of typed records, a tag per kind of record, and H as SHA-256 over the tag and the encoding. A change to what a digest covers changes every key that takes it.

## 1. The spec: parts and digests

### 1.1 The parts

| Part | Kind | Holds | Enters |
|---|---|---|---|
| `packages` | output | sources, the request, the variant, preseeds, the initramfs, apt's options, seeds | the packages key, and the resolution key |
| `software` | output | downloads by digest and where each is placed; `software.sh` | the software key |
| `config` | output | the file tree; groups, users and members; presets; tmpfiles; `customize.sh` | the config key |
| `data` | slot | data entries, each a directory in a class, bound at its path | no key |
| `secrets` | slot | secret files, password secrets and identity items, by name | no key |
| `boot` | slot | whether the slot is mutable; the kernel's command-line parameters | no key |
| `live` | other | the consumers of the target's paths, for live changes | no key; read by the builder to plan a live trial |
| `exports` | other | what this target publishes to its environment | no key; read by other targets' renders |
| `meta` | | target, base, member, environment, placement | no key |

- **Every part is in every spec,** an empty one too, since the keys and the spec digest need each part's digest: an empty part is its record with each field empty, a field left out only when it is optional and absent.

### 1.2 Output parts

```
packages
  sources
    suite              string
    architecture       string
    components         set of component, in fixed order main contrib non-free non-free-firmware
    archive            timestamp
    updates            bool
    security           timestamp; absent when the pocket is off
  request              set of package names
  variant              apt for metal and vm; container for a container
  preseeds             map question → { owner, type, value }
  initramfs            { modules: set of names, microcode: none | generic }; absent for a container
  apt                  { install_recommends }
  seeds                users: map name → { uid, gid? }; groups: map name → { gid }

software
  downloads            map path → { sha256, owner, group, unpack: file with mode | tar with strip }
  scripts              list of { task, order, content_digest }        software.sh, in order

config
  tree                 map path → one of
                         file       { content_digest, mode, owner, group }
                         link       { target, owner, group }
                         directory  { mode, owner, group }
  groups               map name → { gid? } | package
  users                map name → { uid?, group, gecos, home, shell } | package
  members              set of (user, group)
  presets              map unit → enable | disable
  tmpfiles             map path → { type, mode?, owner?, group?, age?, argument? }
  scripts              list of { task, order, content_digest }        customize.sh, in order
```

- **The variant is a function of placement,** never a task. A container's variant changes its resolution key, so a host and its container never share a packages layer. `container` is a placeholder: it enters the key, but render asks no resolution for it, so its packages key stays needed, with `--resolve` too, and that is no error.
- **The initramfs configuration is render's,** written from the part's two fields; `microcode` is `none` on a VM and `generic` on metal, since placement enters no key. The spec names the file's content digest beside the part, outside the part's digest, which the two fields already make.
- **`seeds` are the fixed ids build writes before any package is configured:** every package user and group, and every owner of a data path, a secret or an identity file. They change what the packages layer builds, so they enter its key; they don't change what apt resolves, so not the resolution's.
- **`install_recommends` is the part's one option.** hearth's fixed apt and dpkg options are constants of the encoding's version: changing one changes every key.
- **A download is what it is, not where it comes from.** Its URL stays outside the digest, as a fetch hint beside the part (a map from SHA-256 to URL), so moving a release to a mirror rebuilds nothing. Two downloads of one SHA-256 give the hint the URL of the first by path.
- **Owners are names** in every part, which build resolves in the layer. A package user or group is a name only.
- **Render adds** `/etc/subuid` and `/etc/subgid` to the tree when a user has a subordinate range, and a `tmpfiles` line of type `d` for each data entry's mode and owners.

### 1.3 Slot parts

```
data
  entries              map name → { class: core | data | cache, path }
secrets
  files                map secret name → { path, mode, owner, group }
  passwords            map user → secret name
  identity             map item → { kind, algorithm?, path, public_path?, mode, owner, group }
boot                   { mutable, params }: mutable from placement; params the kernel's command-line
                         parameters, a list in order, empty for a container
```

- **Slot parts never enter a layer key:** changing one makes a new slot of the same output.
- **The secrets part holds names, never values:** the activator writes them into a slot from the secret store.

### 1.4 Other parts and meta

```
live                   map path → list of { task, unit?, action }, in path order, each path's consumers
                       by task, then unit (none first), then action; a path ending in `/` covers its subtree
exports                map task → map name → value, empty when no task exports, every integer in a value
                       at any depth as its decimal text (1.6)
meta                   { target, base, member?, environment, placement { kind, firmware?, hardware?, on? } }
```

- **Exports have a digest** so a target's own diff shows what it publishes; a change reaches its readers through their own parts.
- **Meta enters no key:** two targets whose output parts agree share an output, whatever their names.
- **The live part enters no key:** how a change is applied is not what a slot holds, so a change to `live` entries alone builds and prepares nothing.

### 1.5 Keys

```
part digest        = H("part:<name>", the part's record)
resolution key     = H("resolution", sources, request, variant, apt)                 2.1
resolution digest  = H("closure", list [ list [ name, architecture, version, sha256 ] … ])  2.2
packages key       = H("packages", resolution digest, packages part digest)
software key       = H("software", packages key, software part digest)
config key         = H("config", software key, config part digest)                   the output's name
spec digest        = H("spec", map part name → part digest, meta's among them)
```

- **The packages key takes the closure's digest,** not the resolution's key: two builders that resolved one key to different closures (another apt, say) name their layers differently, and a key never names two sets of installed packages.
- **The output is the config layer,** and its key is the output's name.
- **The spec digest** answers "did anything change for this target"; the commit id rides beside it, outside every digest, so two commits that render the same give the same digests.
- **The layer keys are known only with the resolution:** a spec gives the resolution key, and the layer keys when the store holds that key's record; otherwise the key is needed.

### 1.6 What render needs from the encoding

- **The encoding has no signed integers,** and an integer setting may be negative, so every integer in an export's value, at any depth, enters as its decimal text; every other integer in a part (ids, modes, orders) is unsigned.
- **A field's name in the encoding is its JSON name:** a two-word field is snake case (`content_digest`, `install_recommends`, `public_path`).

## 2. Resolution

### 2.1 The key

```
resolution key = H("resolution", sources, request, variant, apt)
```

- **It covers everything that changes what apt resolves:** the sources (suite, architecture, components, snapshot timestamps, pockets), the requested packages, the bootstrap variant and `install_recommends`; hearth's fixed options change it through the encoding's version. os's covered the sources' text and the names alone, so changing the architecture reused a stale resolution.
- **It leaves out what does not:** preseeds, the initramfs, the seeds, the proxy and where the bytes come from.

### 2.2 The record

```
resolution record
  key           the resolution key                                           2.1
  inputs        sources, request, variant, apt: the key's values, as the packages part holds them
  sources       per source line: uri, suite, components;
                  its indices in the cache, each [ path, size, sha256 ]: InRelease first, then each
                  Packages index
  closure       per package: name, architecture, version, source, filename, size, sha256,
                  sorted by name, then architecture
  digest        H("closure", list [ list [ name, architecture, version, sha256 ] … ]),
                  in the closure's order                                     the resolution digest, 1.5
  made          { at, apt, mmdebstrap, costs: { fetched, took } }            outside the digest
```

- **A record of the store,** found by its key and pinned by the layers whose keys use its digest.
- **The digest covers what is installed,** not where it came from: a package's source and filename stay outside it.
- **The indices are kept:** each source line's `InRelease` and each `Packages` index apt verified move into the store's cache by SHA-256, so a build reads offline the indices apt checked.
- **`made` is outside the digest** and says how the record came to be: `at`, the wall time it is recorded; `took`, the run's duration; `fetched`, the bytes apt reports on its `Fetched` line, or 0 when it prints none. `apt` and `mmdebstrap` are empty: a simulate run prints neither tool's version.
- **Once recorded, a key's closure does not change** on that builder: render reuses it until the record is collected. Re-resolving the key later, with another apt, may give another closure, and so another packages key (1.5).

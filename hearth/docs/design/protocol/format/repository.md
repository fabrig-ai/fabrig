Contract: the files, documents, names and merging of an IaC repository as hearth reads it; every repository a person or an agent writes for hearth, and render's decoder, depend on it.

# The IaC format: the repository

The repository at a revision is render's whole input: nothing on a command line, on the machine or in the process's environment changes a spec. How targets are made from it is [`targets.md`](targets.md); what a task declares, [`tasks.md`](tasks.md); the settings' types, [`schema.md`](schema.md); the template language, [`templates.md`](templates.md). The error kinds named here (`repository`, `decode`, `composition`, `schema`, `reserved`, `evaluation`) are render's ([render's map](../../domain/render/README.md)).

## Layout

```
<repository>/
├── fleet.json                          defaults for every target: the sources, fleet-wide constants
├── envs/
│   ├── lab.json                        defaults for every target in lab
│   └── prod.json                       defaults for every target in prod
├── hosts/
│   ├── x1/
│   │   ├── x1.json                     the base: a system described once
│   │   └── x1-prod.json                the base in prod: makes the target x1-prod
│   └── stoa/
│       ├── stoa.json                   a cluster's base, with its members
│       └── stoa-lab.json               makes stoa-1-lab, stoa-2-lab, stoa-3-lab
└── tasks/
    └── ssh/
        ├── task.json                   the declaration
        ├── README.md                   optional, never read
        ├── tree/                       files installed at the same path under /
        │   └── etc/ssh/sshd_config.d/local.conf.j2
        ├── templates/                  templates rendered to computed paths
        │   └── authorized_keys.j2
        ├── customize.sh                an escape hatch in the config layer
        └── software.sh.j2              an escape hatch in the software layer
```

- **Render reads `fleet.json`, `envs/`, `hosts/` and `tasks/`.** Any other file (a `README.md`, `lab-ca/lab.crt`) is read only when a setting of type `file` names it. Every path in the revision is UTF-8; one that is not is a `repository` error.
- **Under `hosts/<base>/`** the documents are `<base>.json` and `<base>-<env>.json` for environments that exist in `envs/`. Any other `.json` directly in it is an error; deeper, a `.json` is another file. Other files (a base's own nginx site) may sit beside them, named by `file` settings.
- **A task directory holds `task.json` and only the entries above,** `README.md` among them. Anything else is an error, so a misspelt `tre/` fails instead of being ignored. Every file under `templates/` must be used by a `files` entry.

## Documents

- **Strict JSON (RFC 8259),** one object per file, in UTF-8. Duplicate keys are an error at every depth. Numbers are integers within i64: a fraction or an exponent is an error. No string or key may hold U+0000.
- **`_note` is the one annotation.** A string allowed in any object, it is dropped when the document is decoded: it never reaches merging, a schema, a template or a digest, so editing a note changes no spec. A `_note` that is not a string is a `decode` error.
- **No document is a template.** Values in `fleet.json`, `envs/` and `hosts/` are data, taken literally. Only the declarations of a `task.json` and `*.j2` files are evaluated.
- **What the format does not build yet is refused, never ignored:** an undeclared field is an error at its key, and so are a placement's `ids`, `binds`, `capabilities`, `network` and `bridge`, a container's `mutable` whatever its value ([`targets.md`](targets.md)), a download's `artifact` ([`tasks-software.md`](tasks-software.md)) and a task's `checks` ([`tasks.md`](tasks.md)).

## Bounds

Render's limits are configured; these are the shipped defaults, and what passes one fails what holds the excess.

| Limit | Default |
|---|---|
| a JSON document; its depth; keys in an object, a `_note` counted | 256 KiB; 32; 4,096 |
| a template; an expression, wherever it stands | 256 KiB; 4 KiB |
| nesting of statements in a template; of an expression | 32; 64 |
| a static file, or a `file` setting's target | 64 MiB |
| targets in a revision; tasks; settings in a task | 1,024; 1,024; 512 |
| entries one `task.json`'s declarations expand to for one target | 65,536 |
| data entries of one target | 64 |

## Templates and static files

- **A file whose name ends in `.j2` is a template; every other file is static.** `tree/etc/ssh/sshd_config.d/local.conf.j2` renders to `/etc/ssh/sshd_config.d/local.conf`; `tree/etc/issue.net` is copied byte for byte. The same rule holds for `customize.sh(.j2)` and `software.sh(.j2)`; everything under `templates/` must be a template.
- **A destination that itself ends in `.j2`** is written as `NAME.j2.j2`: the suffix is stripped once.
- **One source a destination:** a task that holds both `NAME` and `NAME.j2` (in `tree/`, or `customize.sh` or `software.sh` beside its `.j2`) is a `repository` error at the second in byte order, the first its `also`. Across tasks, one path from two is a collision ([`tasks.md`](tasks.md)).
- **A template is a file with a name.** A symbolic link whose name ends in `.j2`, and a `.j2` alone, which would install at its directory's path, are `repository` errors.
- **Templates are UTF-8 with `\n` line ends;** a `\r` in a template is an error. Static files are bytes, never parsed.

## Names

| Name | Form | Notes |
|---|---|---|
| base, environment, member | `[a-z0-9]`, then `[a-z0-9-]`, not ending in `-` | no dot |
| target | made from them ([`targets.md`](targets.md)), at most 63 bytes | no dot; never `hearth` |
| task, setting, object field, export | `[a-z]`, then `[a-z0-9_]` | identifiers in expressions |
| guard | `[a-z]`, then `[a-z0-9_]` | printed in its error, never in an expression |
| data | `[a-z]`, then `[a-z0-9-]`, at most 32 bytes | names a directory in its class; no dot |
| secret | segments of `[a-z0-9._-]` joined by `/`, at most 255 bytes | no `.` or `..` segment |
| key of a map setting | any string of 1 to 255 bytes | |

- **No dots in target and data names:** a target's subvolumes and boot files are named `<target>.<suffix>`, and a restore's `<name>.restoring` sits beside a data entry's directory.
- **`hearth` is never a target,** since `@hearth.store` and `@hearth.state` share the btrfs top level with targets' subvolumes.
- **A name out of form is a decode error at its key.**

## Merging

### RFC 7386

```
merge(target, patch):
    if patch is not an object:      return patch                 scalars and lists replace
    result = target if target is an object, else {}
    for key, value in patch:
        if value is null:           remove key from result
        else:                       result[key] = merge(result[key], value)    a missing key is not an object
    return result
```

- **Each layer is a patch** over the result of the layers above it ([`targets.md`](targets.md)), but for `placement`, which a layer replaces whole. Objects merge key by key; `null` deletes; scalars and lists replace. The result never holds `null`, and no setting can: the schema has no null type, and an absent optional setting is simply absent.
- **A `null` a merge would carry is an error where it is written:** one inside a list (`[1, null]`, `[{"a": null}]`), which replaces whole, is a `decode` error in a document and a bad default in a `task.json`; one in a placement is a wrong type.
- **Values keep where they came from.** Each composed value carries the file, line and column of the layer that set it, so an error names the layer at fault.

### Collections are maps keyed by name

- **A collection is a map keyed by name:** accounts, keys, peers, domains, modules, parameters. A later layer then adds, changes or removes one entry. `hosts/mail/mail.json`:

  ```json
  { "users": { "accounts": { "alice": { "uid": 1000 }, "bob": { "uid": 1001 } } } }
  ```

  and `hosts/mail/mail-lab.json`, which removes bob and adds a tester:

  ```json
  { "users": { "accounts": { "bob": null, "tester": { "uid": 1100 } } } }
  ```

- **A list is for values whose order is their meaning,** which a layer replaces whole: DNS servers in order of preference, a command's arguments.

### Order

- **Maps iterate in key order:** the bytes of the UTF-8 keys, compared lexicographically. Templates, `for_each` and the spec's parts see the same order on every machine. The order of members in a JSON source never matters.
- **Where order matters and keys do not give it, an `order` field says it:** an integer from 0 to 999, default 500. Entries sort by order, then key, then task name. `scripts` ([`tasks.md`](tasks.md)) and boot parameters use it; on the kernel's command line the last `console=` names the primary console. Out of that range, an `order` is a decode error in `scripts`, which is decoded as written, and a schema error in a boot parameter, an entry whose `order` may be an expression.

### Presence, defaults and removal

- **A task present with all its defaults:** `"locale": {}` in `hosts/x1/x1.json`.
- **A task removed in one environment:** `hosts/carbon/carbon-lab.json`, for a laptop whose lab variant is a VM with no Wi-Fi:

  ```json
  { "_note": "An Incus VM has no Wi-Fi.", "wifi": null }
  ```

- **One entry removed, one replaced:** `{"ssh": {"authorized": {"alice": {"old-laptop": null}}}}` drops one key of one user; `{"dns": {"servers": ["10.0.0.1"]}}` replaces the whole list of servers.

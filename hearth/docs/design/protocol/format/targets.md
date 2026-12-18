Contract: how an IaC repository's bases, environments and members make targets, compose their layers and place them; every repository written for hearth, and render's composition, depend on it.

# The IaC format: targets

## Bases, environments and targets

- **A target is a base in an environment.** For each `hosts/<base>/` and each `<base>-<env>.json` beside it whose `envs/<env>.json` exists, there is one target `<base>-<env>`, or one per member of a cluster (Clusters, below). The file may be `{}`. A base alone is not a target.
- **Names are made, never parsed.** Render knows each target's base, member and environment from the files that made it, and never splits a name on `-`. Two targets with the same name are an error: base `stoa-1` in `lab` and member `1` of base `stoa` in `lab` both make `stoa-1-lab`. A name past 63 bytes is an error ([`repository.md`](repository.md), Names).

| Target | Base | Environment | Placement |
|---|---|---|---|
| `x1-prod` | x1 | prod | metal, efi, 7th-gen |
| `west-prod` | west | prod | vm, bios, provider-b |
| `mail-lab` | mail | lab | vm, efi, incus |
| `chat-prod` | chat | prod | container on `east-prod` |
| `stoa-1-lab` | stoa, member 1 | lab | the lab's |

## Composition order

```
task defaults                      the defaults of every task the target has (schema.md)
fleet.json                         defaults for every target
hosts/<base>/<base>.json           the base, without its members key
  members.<member>                   the member, in a cluster
envs/<env>.json                    defaults for every target in <env>
hosts/<base>/<base>-<env>.json     the base in <env>, without its members key
  members.<member>                   the member in <env>
```

- **Each layer is merged onto the result of those above it** ([`repository.md`](repository.md), Merging), so a later layer wins: the environment's defaults apply to every base in it, and the base in the environment comes last, for what belongs to one target alone.

## Which tasks a target has

- **A base, a member and a base-env layer decide presence.** A key naming a task adds it: `"ssh": {}` adds ssh with all its defaults, and `"ssh": {"allow": ["alice"]}` adds it with a setting. `"wifi": null` removes it.
- **`fleet.json` and `envs/` never add or remove a task.** A task's key there sets settings for the targets that have the task; `null` for a task there is an error.
- **A target's tasks** are the keys left after merging its base, member and base-env layers alone, and `hearth`, which every target but a container has ([`tasks-hearth.md`](tasks-hearth.md)). **Its settings** are the merge of every layer, restricted to those tasks.
- **Every task named anywhere must exist** under `tasks/`, and its settings are validated even where no target has it, so a typo in a default fails. A layer's value of a task that none of the targets it composes has (`envs/lab.json` setting wifi, which only prod targets have; a base with no target) is checked alone, as a patch: each name declared, and each value but `null` of its type and form. What only a composed value shows is not checked there: a required setting, and whether a `target` names a target of the environment. Such an error names its task and no target.
- **Reserved keys** of a document name no task: `debian` ([`tasks.md`](tasks.md)), `placement`, `members` and `_note`. Any other key must be a task's name, and its value an object or `null`.

## Placement

`hosts/west/west-prod.json`:

```json
{ "placement": { "kind": "vm", "firmware": "bios", "hardware": "provider-b" } }
```

| Field | Type | Meaning |
|---|---|---|
| `kind` | enum `metal`, `vm`, `container` | where the target runs |
| `firmware` | enum `efi`, `bios` | how it boots; never for a container |
| `hardware` | string | the profile tasks key hardware data by, such as `7th-gen`, `incus`, `provider-b`; never for a container |
| `on` | target | for a container only: its host, a target of the same environment that is not a container |
| `mutable` | bool | `false` by default; `true` leaves the target's slots unsealed and their root read-write, for changes by hand on a development machine; never for a container |

- **Placement is data of the environment.** It may appear in `envs/<env>.json` and in a base-env layer or its members, never in `fleet.json` or a base: a base describes a system apart from where it runs. Every target must have a placement once composed.
- **A placement is whole where it is written:** `kind` always; `firmware` and `hardware` for metal and a VM; `on` for a container. One missing is an error at the placement's `{`, and a field the kind never takes is one at its key. Any other field is refused at its key, `ids`, `binds`, `capabilities`, `network` and `bridge` among them.
- **`placement` and `members` are objects:** `null` for either is an error at the value, never a removal. A placement is replaced, never cleared, and a base-env removes a member by its own key.
- **Placement is replaced whole,** the one exception to RFC 7386: a layer that sets `placement` replaces it entirely, so `envs/lab.json`'s `firmware` and `hardware` never leak into a lab target that its own file places in a container.
- **What placement decides by itself:** the bootstrap variant, and that a container has no kernel, so its initramfs modules and boot parameters must be empty: its packages part has no initramfs, and render refuses a module or a parameter on it. The `boot` task, which installs the kernel, refuses a container by a guard of its own ([`tasks.md`](tasks.md), Requires).
- **`mutable` is a slot's, never an output's.** Render puts it in the `boot` part, so it enters the prepare key and no layer key: a mutable target builds the output its sealed twin would. Render accepts it in every layer placement may be in, on metal and a VM; an environment such as `dev` sets it for all its targets.
- **Everything else that differs by placement is task data** that reads `target.placement`: the gettys masked in containers, the initramfs modules per hardware profile, EFI's tools.

## Containers on a host

- **A container names its host** in `placement.on`. A host's containers are the targets of its environment placed on it; render hands them to the host's templates as `target.containers` ([`templates.md`](templates.md), The context), a map from target name to placement. A container reads no more of its host than that placement, so what else fails on its host leaves it rendering.
- **The host keeps no list of its containers:** placement is the one source.
- **The same environment only.** `chat-prod` runs on `east-prod`; a lab container runs on a lab host. `on` naming no target, a target of another environment, a target with no placement or a container is a `composition` error. `hosts/chat/chat-prod.json`:

  ```json
  { "placement": { "kind": "container", "on": "east-prod" } }
  ```

- **A container's target** has tasks like any target's, but no `hearth` task ([`tasks-hearth.md`](tasks-hearth.md)) and nothing that needs a kernel.

## Clusters

- **A base declares its members** under `members`, a map keyed by member name. Each member's value is a layer of its own: tasks and their settings, and `debian`; `placement` in a base-env's member alone, since a base's member is the base's; never `members`. `hosts/stoa/stoa.json`:

  ```json
  {
    "core": { "hostname": "stoa" },
    "stoa": { "port": 7000 },
    "members": {
      "1": { "stoa": { "index": 1 } },
      "2": { "stoa": { "index": 2 } },
      "3": { "stoa": { "index": 3 } }
    }
  }
  ```

- **Members are named `<base>-<member>-<env>`:** `stoa-1-lab`, `stoa-2-lab`, `stoa-3-lab`. The environment stays last, so every lab target ends in `-lab`. A base with members has no target `<base>-<env>`.
- **A base-env file may change the members** in its environment, under its own `members`: add one, remove one (`"3": null`), or set one's data there, such as its placement. `"members": null` is an error.
- **A base is a cluster in an environment** when its document or its base-env's has `members`. It then makes one target per member left once the two are merged, and none when none is left. A `null` member in a base removes nothing. `members` in `fleet.json` or `envs/` is a `composition` error at its key, as `placement` in a base is.
- **Members see each other through exports** ([`exports.md`](exports.md)), like any targets of the environment: stoa exports its address and index, and each member's templates loop over `exports.stoa`. `target.member` holds the member's name.

## Example: x1-prod

`fleet.json`:

```json
{
  "_note": "Defaults for every target of the fleet.",
  "debian": {
    "suite": "trixie",
    "architecture": "amd64",
    "snapshot": { "archive": "20261001T030405Z", "security": "20261001T031522Z" }
  },
  "core": { "domain": "example.org" },
  "locale": { "timezone": { "area": "Etc", "zone": "UTC" }, "locale": "en_US.UTF-8" },
  "ssh": {
    "port": 2222,
    "authorized": { "alice": { "x1": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA… alice@x1" } }
  }
}
```

`hosts/x1/x1.json`:

```json
{
  "_note": "x1, the laptop: Debian testing and a desktop.",
  "debian": {
    "suite": "forky",
    "pockets": { "updates": false, "security": false },
    "components": { "contrib": true }
  },
  "core": { "hostname": "x1" },
  "host": {},
  "locale": {},
  "boot": { "params": { "audit": { "param": "audit=0" } } },
  "users": { "accounts": { "alice": { "uid": 1000, "groups": ["sudo"], "password": "users/alice.passwd" } } },
  "wifi": {},
  "desktop": { "user": "alice" }
}
```

`hosts/x1/x1-prod.json`:

```json
{
  "placement": { "kind": "metal", "firmware": "efi", "hardware": "7th-gen" },
  "debian": { "components": { "non-free-firmware": true } },
  "firmware": {}
}
```

- **x1-prod's tasks:** core, host, locale, boot, users, wifi, desktop and firmware, and `hearth`, which render adds. Not ssh: `fleet.json` set its port and keys, but defaults add no task.
- **Its sources:** forky, main, contrib and non-free-firmware, with no updates or security pocket, from the archive snapshot of `fleet.json`.

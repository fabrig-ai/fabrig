Contract: how a task names secret files, password hashes and identity in `task.json`; every repository written for hearth, render, and the activator that writes them into a slot depend on it.

# The format's tasks: secrets and identity

Secrets and identity are named, never held: no byte of a secret or of identity is in a repository, a spec or an output. Entries here are maps of entries, with `if` and `for_each` ([`tasks.md`](tasks.md)).

## Secret files

- **`secrets` is a map keyed by the secret's name in the secret store** ([`repository.md`](repository.md), Names), with `path` (required), `mode` (default `0600`), `owner` and `group` (default `root`; names with fixed ids, [`tasks.md`](tasks.md), that the activator resolves in the slot), `if` and `for_each`:

  ```json
  {
    "secrets": {
      "mail/dkim/{{ key }}.key": {
        "for_each": "settings.domains",
        "path": "/etc/dkimkeys/{{ key }}.key",
        "mode": "0640", "group": "opendkim"
      }
    }
  }
  ```

- **The activator writes each into the slot at prepare,** from the root-only secret store. A missing secret fails the prepare, not the render: render never sees the store.
- **Paths:** a secret's path may not be one the file tree, another secret or identity gives, nor lie under a data path; a collision is an error. A path beneath `/var` is allowed, and is written into the slot's own `/var`.
- **Never `hearth`'s to read:** a secret's mode gives others nothing (no bit outside `0770`: no setuid, setgid or sticky bit), and its owner is neither user `hearth` nor a group `hearth` belongs to, such as `systemd-journal` ([`tasks-reserved.md`](tasks-reserved.md)).
- **Rotating a secret changes no part:** the activator prepares a new slot of the same output.
- **TLS keys are secrets.** Build removes the snakeoil pair that ssl-cert's postinst makes, so a task that serves TLS declares its private key as a secret file, such as `"mail/tls/mx1.key": {"path": "/etc/ssl/private/mx1.example.org.key", "mode": "0640", "group": "ssl-cert"}`, with `ssl-cert` declared from its package with a fixed id. A certificate a machine obtains itself (ACME) lives on persistent data instead.

## Password hashes

- **An account's `password` names a secret** that holds its hash, as crypt(3) writes it ([`tasks.md`](tasks.md), Users). The activator applies it to the slot's shadow file at prepare, the one edit it makes to a packaged file. An account without one stays locked.

## Identity

- **Identity belongs to a target on its machine.** The activator generates each item once, when it is missing, keeps it in the secret store, writes it into every slot at prepare, and reports its public half as a fact, which a person records in the repository as data ([`exports.md`](exports.md)).
- **`identity` is a map keyed by item name,** each with `kind`, its own fields, `path`, an optional `public_path`, `mode` (default `0600`), `owner` and `group` (default `root`; fixed ids, never `hearth`'s), `if` and `for_each`:

  | Kind | Fields | Public half |
  |---|---|---|
  | `ssh-host-key` | `algorithm`: `ed25519`, `ecdsa` or `rsa` | the `.pub` line |

  ```json
  {
    "identity": {
      "ssh-ed25519": {
        "if": "settings.allow", "kind": "ssh-host-key", "algorithm": "ed25519",
        "path": "/etc/ssh/ssh_host_ed25519_key", "public_path": "/etc/ssh/ssh_host_ed25519_key.pub"
      }
    }
  }
  ```

- **The kinds are a closed list** that grows with the activator's operations: any other `kind` is refused.
- **Never `hearth`'s to read,** as a secret: an item's `mode`, its private half's, has no bit outside `0770`.
- **The machine-id is every target's,** never declared: each target on each machine has its own, kept across its slots.

## What the spec holds

- **Names and places, never values:** the secrets part holds secret names with their paths, modes and owners; accounts' password secret names; identity items' names, kinds and paths.

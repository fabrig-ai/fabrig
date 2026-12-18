Contract: how a task declares downloaded software in `task.json`; every repository written for hearth, render, and the build that fetches and places it depend on it.

# The format's tasks: software

## Downloads

- **`software` is a map of entries keyed by name** ([`tasks.md`](tasks.md)); a download is fetched by its SHA-256 into the builder's content-addressed cache and placed in the software layer, in one of two ways:

  | Field | `file` | `tar` | Meaning |
  |---|---|---|---|
  | `url` | required | required | where to fetch it; outside the part's digest |
  | `sha256` | required | required | 64 lowercase hex digits: what it is |
  | `unpack` | `"file"` | `"tar"` | a single file, or an archive the target's `tar` unpacks, detecting its compression |
  | `path` | required | required | the file's path; the directory the archive unpacks into |
  | `strip` | | default 0; 0 to 255 | leading path segments dropped, as `tar --strip-components` |
  | `mode` | default `0755` | | the file's mode, at most `0777` |
  | `owner`, `group` | default `root` | default `root` | the owners of the file, or of every file and directory the archive gives |

  A field in the other way's column only (`strip` on a `file`, `mode` on a `tar`) is an error.

  ```json
  {
    "software": {
      "forgejo": {
        "url": "https://codeberg.org/forgejo/forgejo/releases/download/v15.0.0/forgejo-15.0.0-linux-amd64",
        "sha256": "…", "unpack": "file", "path": "/opt/forgejo/bin/forgejo"
      },
      "ripgrep": {
        "url": "https://github.com/BurntSushi/ripgrep/releases/download/15.1.0/ripgrep-15.1.0-x86_64-unknown-linux-musl.tar.gz",
        "sha256": "…", "unpack": "tar", "strip": 1, "path": "/opt/ripgrep"
      }
    }
  }
  ```

- **Modes:** a `file` takes its `mode`; an archive's files keep the modes it records. `path`, and any parent missing, is made `0755`.
- **Owners:** software is placed in the software layer, before any sysusers user exists. So an owner or group is `root`, or a package user or group with a fixed id ([`tasks.md`](tasks.md), Users), which build seeds before any package installs; render refuses any other. An archive is unpacked with `--no-same-owner`, whatever owners it records, and its files then take the entry's owners.
- **No setuid, setgid or file capability:** a `file`'s mode has no such bit, and an archive whose members carry setuid or setgid fails the build. A program that needs privilege comes from a package.
- **Paths are beneath `/opt` or `/usr/local`,** never either itself, and outside every path of the file tree and every other download's: an overlap is an error. hearth's own binary is `/usr/local/bin/hearth` ([`tasks-hearth.md`](tasks-hearth.md)).
- **A version moves with its digest.** A task pins both in `task.json`; a bump edits both, in one change whose rendered diff shows it.
- **An `artifact` field is refused at its key:** artifacts are not built yet.

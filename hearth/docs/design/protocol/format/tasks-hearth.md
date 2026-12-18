Contract: the built-in `hearth` task, which targets have it and what its declaration holds; every repository written for hearth, render, and the machines that run the release it pins depend on it.

# The format's tasks: the hearth task

## The hearth task

- **Every target has the `hearth` task,** but a container (below), without naming it: render adds it, and `"hearth": null` is an error: in any layer, `fleet.json` and an environment's included, it is a `reserved` error at the key, and no other kind reports it. Every such output then carries hearth's binary, its activator's unit (which starts the steward, which starts builders) and its user. Its files are in the repository like any task's, `tasks/hearth/`, so the release a fleet runs is pinned by a change. A revision without them fails each target that has the task, as any task that does not exist does, and its containers render.
- **But a container's:** render adds no `hearth` task to a container's target, and naming it there, in its base, member or base-env layer, is a `reserved` error at the key. The `hearth` settings of `fleet.json` and of an environment reach no container, since it lacks the task. Its host's builder builds its output and its host's activator prepares it.
- `tasks/hearth/task.json`:

  ```json
  {
    "doc": "hearth itself: its binary, its activator's unit, its user, its tools and its alarms.",
    "settings": {
      "alarms": {
        "type": { "map": { "object": {
          "warning": { "type": "int", "optional": true, "doc": "The threshold of a warning." },
          "critical": { "type": "int", "optional": true, "doc": "The threshold of a critical alarm." }
        } } },
        "default": {
          "disk_free_percent": { "warning": 10, "critical": 5 },
          "disk_free_gib": { "warning": 5, "critical": 1 },
          "memory_available_percent": { "warning": 10, "critical": 5 },
          "pressure_some_percent": { "warning": 20 },
          "pressure_full_percent": { "critical": 10 }
        },
        "doc": "Resource alarms' thresholds."
      }
    },
    "packages": { "git": {}, "mmdebstrap": {}, "uidmap": {}, "openssh-client": {} },
    "software": {
      "hearth": {
        "url": "https://git.example.org/ai/hearth/releases/download/v0.1.0/hearth-x86_64-linux",
        "sha256": "…", "unpack": "file", "path": "/usr/local/bin/hearth", "mode": "0755"
      }
    },
    "users": {
      "hearth": {
        "uid": 59999, "home": "/nonexistent", "groups": ["systemd-journal"],
        "subordinate": { "base": 262144, "count": 65536 }
      }
    },
    "presets": {
      "hearth-activator.service": { "action": "enable" },
      "systemd-sysext.service": { "action": "disable" },
      "systemd-confext.service": { "action": "disable" }
    }
  }
  ```

  with `tree/etc/systemd/system/hearth-activator.service`, the activator's unit; `tree/usr/local/lib/hearth/askpass`, which gives git the fetch's credential; and `tree/etc/hearth/alarms.json.j2`, which is `{{ settings.alarms | tojson }}`.
- **Where hearth's files live:** under `/usr/local` and `/etc`, as every download and every task file does ([`tasks.md`](tasks.md), The file tree; [`tasks-software.md`](tasks-software.md)), since the rest of `/usr` is Debian packages' alone.
- **The uid, gid and range are constants of the task,** not settings: every slot of a machine mounts the same `@hearth.store`, owned by them. The range is 64 Ki at base 262144. The uid 59999, with its own group of the same id, sits at the top of the ids adduser hands to people from 1000 up, and away from the system ids packages take below 1000.
- **`systemd-journal`** lets the steward read the journal for telemetry; its builder runs with no supplementary group. So no secret or identity file may be owned by that group ([`tasks-reserved.md`](tasks-reserved.md)).
- **`systemd-sysext` and `systemd-confext` are disabled.** Debian's `90-systemd.preset` enables both; hearth makes its live overlays itself, and a boot service that merged an extension would stack it over them, or over a root it was not made for after a soft reboot.
- **The tools** hearth runs as child processes come from Debian: git for render, mmdebstrap and `newuidmap` for builds, and `ssh-keygen` for the activator's host keys ([`tasks-secrets.md`](tasks-secrets.md)).

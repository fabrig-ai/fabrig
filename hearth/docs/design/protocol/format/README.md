# The IaC format

## Purpose

The format people and agents write a fleet's repository in: which machines exist, where each runs, and what each installs, as data that hearth renders into specs. It is a published surface, so its documents are its contract; hearth has no schema files. It serves whoever writes a repository and render, which reads one ([render's map](../../domain/render/README.md)).

## Ideas

- **Repository:** `fleet.json`, `envs/`, `hosts/` and `tasks/` at a revision decide every spec; nothing on a command line or a machine does.
- **Target:** a base in an environment, or one per member of a cluster. Names are made from files, never parsed.
- **Layers:** task defaults, fleet, base, member, environment, base in the environment, merged by RFC 7386: objects key by key, `null` removes, anything else replaces, lists included. Collections are maps keyed by name.
- **Presence:** only a base, a member and a base-env layer add or remove a task; `fleet.json` and `envs/` only set settings of the tasks a target has.
- **Placement:** where a target runs (metal, VM, or a container on a named host), with its firmware and hardware profile; data of the environment.
- **Task:** one concern declared in `task.json`: settings and their schema, reads, packages, files, users, data, secrets, identity, software, boot parameters, exports, live consumers, escape hatches.
- **Entry:** most declarations are maps of entries with `if` and `for_each`, their keys and strings interpolated.
- **Schema:** every setting has a type, a default or `optional`, and one line of doc.
- **Template:** a `*.j2` file in a small, inert Jinja subset; every other file is copied as bytes.
- **Export:** a fact a task computes from its own settings, read by the targets of the same environment that declare the read.
- **Named secrets and identity:** a task names a secret or an identity item and where it goes; the activator writes it at prepare.
- **Data class:** persistent directories in `core`, `data` or `cache` subvolumes, bound at a program's own path.
- **The hearth task:** hearth's own binary, unit and user, a task every target but a container has without naming it.

## Invariants

- A spec is a function of the revision and the target alone.
- Nothing in a repository is silently ignored: an unknown key, an undeclared setting or field, and a key the format does not build yet are errors, each with its file and line.
- No byte of a secret or of identity is in a repository, a spec or an output.
- Maps iterate in the byte order of their keys, on every machine.
- Exports never cross an environment, and are computed from settings only, so they cannot form a cycle.
- Every user or group that owns persistent data, a secret or identity has a fixed id.
- What a later step would refuse (a reserved path, unit, key or owner), render refuses first.

## Edges

- **Render** decodes, composes, validates and expands the format into a target's spec and its parts; its error kinds and limits are its own ([render's map](../../domain/render/README.md)).
- **Build** applies the packages, software and config parts ([build's map](../../domain/build/README.md)); the **activator** writes secrets, identity, data binds and boot parameters at prepare ([activator's map](../../domain/activator/README.md), [slots' map](../../domain/slots/README.md)).
- **The machine** names subvolumes and boot files after targets and data classes ([machine's map](../../domain/machine/README.md)).
- **The client** prints render's errors against the files and lines of the repository ([client's map](../../client/README.md)).

## Decisions

- A new format, with no converter from os's configurations: os's inferred kinds, concatenated lists and undeclared settings could not be carried.
- Lists replace on merge, and collections are maps: os concatenated lists, so a variant could never drop or replace an entry.
- Defaults never add a task, so `fleet.json` can set the SSH port without putting an SSH server on every target.
- Placement is replaced whole, the one exception to RFC 7386, so an environment's firmware never leaks into a container placed by its own file.
- A container names its host; the host keeps no list, so the two never disagree.
- Exports are read by task, as roles, and stay in their environment: a lab target can never carry production's keys.
- Public halves of secrets are recorded in the repository as data: render never sees a secret, so it cannot derive them.
- A `.j2` suffix marks a template: static files stay inert bytes, an agent sees from a name what is evaluated, and no list in `task.json` drifts from the files; two trees were rejected for splitting one destination.
- Templates are a subset with no macros, includes or calls, undefined only where optional: an agent's typo fails at render instead of dropping a file.
- hearth parses its own templates; MiniJinja is only the test oracle, since step code takes no template engine.
- Secrets are written into the slot at prepare, never into an output; rotating one prepares a new slot of the same output.
- Software is fetched by digest and pinned with its version in `task.json`, so a bump is one reviewed change.
- Persistent owners take fixed ids, since a postinst or sysusers would renumber them when the packages layer is rebuilt.
- Users a package makes (`postfix`) are declared by the task that installs it, so render knows them and the activator can check they exist at prepare.
- Data lives in per-class subvolumes, bound at each program's default path, so no program is configured for it and a snapshot is atomic across a class.
- Escape hatches are ordered fragments, each its own `sh -eu` script, so an error names its task and nothing leaks between them.
- What the format does not build yet is refused at its key rather than ignored.

## In the code

- `hearth-protocol-config`: strict JSON, documents, `task.json` declarations, schemas and entries, names and decode limits.
- `hearth-protocol-template`: the template and expression language.
- `hearth-domain-render`: composition, validation, expansion, reserved paths, evaluation, exports and parts; `hearth-domain-render-vocabulary` holds the shared types and errors.
- Worlds: `hearth/tests/config` (with `examples/`), `hearth/tests/template` (MiniJinja as oracle), `hearth/tests/render`; example repositories under `hearth/testing/hearth-test-fixtures`.

## Contracts

- [`repository.md`](repository.md): layout, documents, bounds, templates and static files, names, merging.
- [`targets.md`](targets.md): composition, presence, placement, containers and clusters.
- [`schema.md`](schema.md): settings' types, defaults, reads and errors.
- [`exports.md`](exports.md): declaring and reading exports.
- [`tasks.md`](tasks.md): `task.json`'s declarations and their entries.
- [`tasks-secrets.md`](tasks-secrets.md): secret files, password hashes and identity.
- [`tasks-software.md`](tasks-software.md): downloads.
- [`tasks-reserved.md`](tasks-reserved.md): what hearth reserves.
- [`tasks-hearth.md`](tasks-hearth.md): the built-in `hearth` task.
- [`tasks-live.md`](tasks-live.md): live changes and their consumers.
- [`templates.md`](templates.md): the template language.

## Open questions

- What is asked for and not built, and the questions that await the user: [`unbuilt.md`](unbuilt.md).

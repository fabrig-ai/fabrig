# Render: asked for and not built

- The builder's own bare clone in the store, the only repository a daemon renders, kept current by a `fetch` job from its steward: the one git command that reaches the network, with the builder's read credential (a forge token through an askpass program, or a deploy key over SSH), never one in the URL. From render's `README.md`, "The builder's clone and its fetch".
- The daemon's builder resolving the keys its jobs need as they need them. From render's `spec.md`, "When render resolves".
- A checks part in every spec: from M3 the units whose failure does not block a bless, and from M5 the target's checks rendered as its other declarations. From render's `README.md` and `spec.md`.
- Probes with `from`: rendered into the exporting task's exports with the target probed, and into the checks part of each target of the environment that has the task `from` names. From render's `README.md`, "Checks and probes".
- A `checks` error kind refusing a `blessing` check with `from`, a `from` no target of the environment has, and a command check whose `user` is `root` or neither `nobody`, a sysusers user nor a declared package user. From render's `errors.md` and `README.md`.
- The diff's part change for the checks part. From render's `diff.md`.
- Containers placed on one host whose id ranges overlap each other or the builder's refused as a `composition` error. From render's `README.md` and `errors.md`.
- A container's own parameters (ids, binds, capabilities, network, bridge) in its boot part and its meta's placement, and a `composition` error for such parameters on a target of another kind. From render's `spec.md` and `errors.md`.
- A `reserved` error for a host's preset that enables one of its containers' nspawn units. From render's `errors.md`.
- Settling what mmdebstrap is given for a container's variant, so that a container's packages are resolved; until then its packages key stays needed. From render's `spec.md`.
- Artifacts in the software part: a pinned artifact by its key, a head artifact by its recipe and the digest of its sources' listing, and a head artifact's resolved key entering the software key. From render's `spec.md`.
- The data part's policies by class: snapshots from the `hearth` task's settings, and backups with the peer and recipient read from the `backup_peer` task's exports. From render's `spec.md`.
- Recording apt's and mmdebstrap's versions in a resolution record, from each tool's `--version`; the record gives both as empty strings. From render's `spec.md` and its status file.
- The rendered diff's rebuild time, from each layer's last recorded cost when the builder has built the target before. From render's `diff.md` and its status file.
- A test that a file event waits behind resumed cache work in `hearth-service-builder`: no test pushes a file event while work is pending, so whether one fails with the guard out of that loop is unknown. From render's `crates.md` status file.
- Question: who posts the rendered diff at a change's head (the lab, CI or temper's gate, as a status is), and whether a change touching many targets is folded by identical part changes. From render's `diff.md`.

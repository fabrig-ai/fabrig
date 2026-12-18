# hearth

Immutable machines, built from a revision: the daemon that renders, builds and runs a machine's outputs. Start from the tree's map, `hearth/docs/design/README.md`, then read the map of each area you work in; what is asked for and not built is in the `unbuilt.md` beside each map.

- **hearth builds on skein alone:** it depends on no crate of smith, jig or temper, and none of theirs depends on hearth.
- **Every crate is step code,** except the fakes and test kits under `testing/`, the worlds under `tests/` and the binary's shell, which are ordinary Rust and take a lint profile (`tools/lints/README.md`).
- **Step code depends on skein's crates and hearth's own, and nothing else:** no serde and no template engine; hearth parses its own templates. MiniJinja 2 is a dev-dependency only, pinned to an exact version, as the template world's oracle (render's map, `hearth/docs/design/domain/render/README.md`).
- **Conformance, real builds and the VM tier** are outside the gate (the testing map, `hearth/docs/design/testing/README.md`).

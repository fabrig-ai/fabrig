# temper's command lines: unbuilt

What the area's old documents asked for that the code does not build, one item a line, with the document it came from.

- `temper-box`'s binary suite still launches the binary once for each row of its table (`temper/bin/temper-box/tests/suite/table.rs`); the rows were to be the box shell crate's unit tests, with the suite launching the binary once per path (the cli README's status file).
- Two tests of the journeys tool, in `temper/bin/temper-client-journeys/tests/suite/journey_pages.rs` and `look_refresh.rs`, still read `PATH` from the process under an `expect` whose reason starts `cli C4`; every test was to read the environment through temper's test table, leaving no such `expect` (the cli draft's execution file, milestone C4, and the cli README).
- The site's release, milestone C7: `temper` served unpacked and stripped at the short link `fabrig.ai/temper/<os>-<arch>`, `temper-box.zst` with its `SHA256SUMS` line in each commit's directory, and the download line `curl -fL https://fabrig.ai/temper/$(uname -s)-$(uname -m) -o temper && chmod +x temper && ./temper box`; the repository's one release job builds and uploads an Apple Silicon artifact and publishes nothing to the site, and the walk where that line starts the box on a fresh machine has not run (the cli draft and its execution and status files).
- smith's relay secret renamed from `SMITH_MCP_SECRET` to `SMITH_INTERNAL_MCP_SECRET`, with the program backend that sets it (the cli draft).
- The other trees' binaries, features and names brought into the convention in their own rounds: the command-line checks still hold exceptions until skein's, smith's, jig's and hearth's rounds (the cli draft).
- `ctl` made public, at the user's word (the cli draft).
- `temper-box`'s checksum written into `temper` by the release build, rather than read from the site's `SHA256SUMS` (the cli draft).
- Shell completions, and `NO_COLOR` (the cli draft).
- Question: should `TEMPER_INTERNAL_BUNDLE=none` stay for development builds' speed, though a plain `cargo build` is to build everything? Adopted for the user's review; to reverse, drop the variable and every development build builds the browser's bundle (the cli draft's status file).
- Question: should `ctl` stay in `temper`, internal, reading "temper as TUI only" with "all ctl should be internal (for now)"? Adopted for the user's review; to reverse, `ctl` leaves `temper` for `temper-box` alone, and a deployment's people and agents have no `ctl` without the whole product (the cli draft's status file).
- Question: the dogfood hacks register, `temper/docs/development/dogfood-hacks.md`, still names `TEMPER_FORGE_NO_REGISTRATION` and `TEMPER_DUMP_LLM`, now `TEMPER_INTERNAL_FORGE_NO_REGISTRATION` and `TEMPER_INTERNAL_DUMP_LLM`; our own deployment sets the first and must set the new name: for the user, that register's words and the deployment's setting (the cli draft's status file).

# temper: unbuilt across areas

Asked for and not built, where the work spans temper's areas or lies outside them: the release, the first public faces and the design pilots, one line each, naming the document it came from. Each area's own work is in the `unbuilt.md` beside its map. The map is [`README.md`](README.md).

## The download

- The release's file: one Linux binary a release, `temper-VERSION-x86_64-linux`, the whole product with its browser bundle embedded, built against the oldest glibc it promises (2.39, on Linux 6.12 or later, x86-64) with its symbols checked, and `temper-VERSION-x86_64-linux.sha256` beside it. From temper's download document (`release.md`) and its status file.
- `temper box` checking at its start what the machine must have (git 2.41 or later, `/bin/sh` and the system's CA certificates) and naming what is missing; only `temper-box init` warns of a missing git. From temper's download document (`release.md`) and its status file.
- `scripts/release.sh VERSION`: builds the file at the tag in a root of the glibc floor's distribution entered with bubblewrap, checks its symbols, writes the checksum, and the files go among temper's releases at the tag. From temper's download document (`release.md`) and its status file.
- The download proved on a fresh machine: rung A walked from the downloaded file, by the help alone, on a machine that has only what the download lists. From temper's download document (`release.md`), its status file and the v0.1.0 draft.
- Question: a static build on a musl target, once skein's shell spawns without glibc's extensions; the default is glibc, its floor said. From temper's download document (`release.md`).
- Question: arm64 Linux, a second file per release; the default is x86-64 alone for v0.1.0. From temper's download document (`release.md`).
- Question: a signature beside the checksum; the default is the checksum alone, from the release's page. From temper's download document (`release.md`).
- Question: Apple Silicon's file among a tag's files, with its checksum, a Developer ID signature and notarization; the default is the site's file alone, signed ad hoc on the runner after its strip. From temper's download document (`release.md`).
- Question: offering the source of Forgejo and forgejo-runner, GPL code the site distributes, beside their files; the default is the site's host's to keep, outside the repository. From temper's download document (`release.md`).
- Question: the client and `temper ctl` showing the version of the deployment they reach, which may differ from their own binary's, as a field of the deployment's document; the default is `--version` alone. From temper's download document (`release.md`).

## v0.1.0, the first public release

- v0.1.0 released: a person downloads one binary, runs `temper box` with their model (ChatGPT or Claude) and their forge (a Forgejo the box owns, or GitHub), and temper runs their work. Its bar: every rung from 0 to B2 passes on ChatGPT with an owned Forgejo, and again with GitHub and with Claude; the reference case's rung C passes whole or close to it, with what is left named for v0.2.0; rungs D, W (for A and B), E on a box and V (the vsr pilot) pass; no finding from the ladder is open; the user has taken the pages and frames the ladder passes through; and the download runs rung A on a fresh machine. From the v0.1.0 draft.
- Acceptance stories for rungs C, D, W, E and V, written in temper's acceptance document once their parts are, beside those of rungs 0 to B2. From the v0.1.0 draft and its status file.
- Question: which of the reference case's acts wait for v0.2.0, if any; decided as rung C climbs. From the v0.1.0 draft.
- Question: whether a rung's pass is one sitting, or more, before the release. From the v0.1.0 draft.
- Question: which parts of Claude through an API key's step 2 are in v0.1.0, weighed once its step 1 has landed. From the v0.1.0 draft.

## The first release's public faces

- The site, fabrig.ai: static, saying what fabrig makes in plain words and presenting temper as its first deliverable with an honest status, the download and links to the other faces; private until there is something to watch or try. From the first-release draft.
- The forge, git.fabrig.ai: fabrig's own Forgejo as a systemd service behind a TLS-ending reverse proxy, holding the code, its changes and its releases, mirrored to GitHub. From the first-release draft.
- temper's own deployment, dev.fabrig.ai: a standalone engine and several workers under systemd, where temper's development runs, readable by anyone without signing in, its history reset when a stored format changes until upgrades' baseline. From the first-release draft.
- The playground served at playground.fabrig.ai as static files. From the first-release draft.
- Question: the names (fabrig, temper, hearth) and which the public sees first; they stick once public, so they're settled before the site launches. From the first-release draft.
- Question: the launch bar; the default is the site, and either dev.fabrig.ai readable or a downloadable v0.1.0. From the first-release draft.
- Question: git.fabrig.ai's forge mode, owned (temper starts it itself) or managed (run by systemd and administered by temper); the default is whichever needs less new design. From the first-release draft.
- Question: a deployment's configuration kept in a repository rather than the store alone; the default is the store alone. From the first-release draft.
- Question: people's names on public pages; for now hidden: no public document carries a party's name, login or number, a person executor's or a role's holder, or a charter's name. From the first-release draft and its status file.
- Question: when the upgrade policy starts; its baseline is proposed as v0.1.0, its date open. From the first-release draft.
- Question: the mirror fallback for public reading, a process holding one observer credential and serving cached pages; for now later, since public reads go to the engine directly behind the public budget and the proxy's cache. From the first-release draft's status file.
- Question: the public budget's figures for dev.fabrig.ai, every profile's being zero (public reading off); proposed: `clients.public.rate` 20 reads a second and `rate_burst` 20, `clients.public.bytes` and `bytes_burst` 2 MiB, `clients.public.answer_bytes` 256 KiB, `clients.public.reads` 8, `clients_http.public_calls` 8, `core.public.goals` 20, `core.public.ended` 20, `core.public.lines` 50, `core.public.depth` 16, `clients.public.max_age` 5 seconds, and the proxy's 5 reads a second and 4 in flight per address, 8 public reads in flight to the engine in all. From the first-release draft's status file.

## The design pilots

- Question: which figures count as the lean-design pilot's success: how far production and public types fall, against how much detail had to be added on demand. From the design-economy draft.
- Question: a second lean-design pilot that builds a designed but unbuilt part from a lean design, to measure the implementer on work with no code to read from. From the design-economy draft.
- Question: converting existing areas to the one-owner rule (a concept's values defined once, by the domain that decides them), area by area, and whether hearth's steward needs render's records in its own domain, which hearth's M3 design decides. From the one-owner draft.
- Question: when the lenient rules for splitting documents at the writer and carrying moves through a merge are tightened, and which go. From the design-upkeep draft.

# Throwaway Forgejo conformance

The Rust tool starts only the pinned Forgejo binary named by
`--forgejo`, with fresh SQLite state on loopback. It creates the
fixture and removes its instance and scratch directory when it ends.
`VERSION` and `RUNNER_VERSION` in
`skein_throwaway_forgejo` pin both binaries.

Both modes, ordinary and component, record into one output:

```sh
cargo run -p forgejo-conformance -- \
  --forgejo <absolute path to the pinned Forgejo> \
  --runner <absolute path to the pinned runner> \
  --scratch target/forgejo-conformance/ordinary --out target/conformance-recording
cargo run -p forgejo-conformance -- \
  --forgejo <absolute path to the pinned Forgejo> \
  --runner <absolute path to the pinned runner> \
  --scratch target/forgejo-conformance/component --out target/conformance-recording --component
```

Record from a clean checkout into ignored `target/` storage. After the receipt
succeeds, copy `facts.txt` into this directory and copy `transcripts/` and
`deliveries/` into `skein/testing/skein-forge-conformance/`. Replay tests read
those two directories through `skein-forge-conformance`'s `corpus` API.

Scratch must be empty or absent, outside `/tmp`. The binary's first version
line and SHA-256 are kept in `transcripts/binary.txt`.

Each case is `transcripts/<case>/{request,response}`: raw HTTP/1.1 bytes.
Authorization is `token MASKED` or `Basic MASKED`. Responses are unframed, with chunking
removed and Content-Length recomputed. JSON key order, whitespace and types
remain as received. Cases replace their own directory only.

The setup group records admin user and token routes under the minimum
admin scope set. It registers newly made token values and their eight-digit
tails before masking, and checks every kept capture for those secrets.
The component facts run under `read:user`, `write:issue`, and `write:repository`.

Maps mask object ids, UUIDs and RFC3339 times by first appearance across the
run, preserving id width and time offset. Quoted and unquoted timestamps share
the same time map keyed by the original timestamp without quotes. Quoted
fractions are dropped; unquoted log fractions retain their width with zero
digits. Numeric resource ids and unrelated text stay unchanged. Ports become 3000; Date and
Last-Modified become 2020-01-01. Numeric resource ids remain stable because
provisioning has a fixed order. Every output is checked for all fixture
secrets before it is written, and response bodies are also checked before
masking. A leak reports the case and secret kind without printing its value.

The same run writes `facts.txt`, with Forgejo and runner provenance followed
by `holds`, `fails` or `unchecked` lines. Pass `--runner` naming the
pinned runner for Actions facts and their transcripts.
The runner connects through its private token file and executes two inline host
shell jobs, one succeeding and one failing; no actions or containers are
downloaded. Without a runner those facts remain unchecked. Webhook deliveries are recorded
in `deliveries/<event-type>/{request,response}` with their own mask map;
the listener holds its answer while status and mergeability probes run.

`--component` drives the forge component through real io sockets on the shell's
ring against a fresh fixture. It replaces only the `component-` facts in
`facts.txt`; it records no transcripts. The same runner flag exercises
Checks and Job through the component; without it those two facts are unchecked.
Start requests are counted separately from logical calls. Every call's cost
is compared with the HTTP request lines counted from socket sends.

The `cli-` facts check migration, users, scoped tokens and dumps through Forgejo’s command line, on a fresh work path and the running fixture. They record only outcomes, never command output or credentials.

The `runner-` facts check secret-file registration, the deprecated offline file command, and the runner’s connection through its token file. A final workflow checks cloning a private repository with the job’s token. No registration file is used by the running runner.

Response unit arrays are sorted. Git pkt-line length prefixes stay intact while
their payloads are masked. Unquoted runner log times use the same canonical
2020 date and first-appearance ordinal as quoted timestamps. Delivery CI requires `--runner`;
recording refuses it when the flag is absent.

`--admin-scopes` records just the setup routes' least-scope grants and
403 refusals on a fresh loopback instance, without Actions or deliveries:

```sh
cargo run -p forgejo-conformance -- --admin-scopes \
  --forgejo <absolute path to Forgejo 17.0.1> \
  --scratch target/admin-scopes --out <output directory>
```

The missing-scope token carries unrelated `read:issue`: Forgejo refuses
empty scope lists. The settings route is also checked anonymously. The
normal setup group records these cases too.

`--create-repository` records repository and contents creation alone, including
README initialization, Actions' default, repeated creation and raw reads:

```sh
cargo run -p forgejo-conformance -- --create-repository \
  --forgejo <absolute path to Forgejo 17.0.1> \
  --scratch target/create-repository --out <output directory>
```

The two focused recording modes write their own facts only. When refreshing the
shared captures, merge those named facts into `facts.txt`, retaining its binary
provenance and the other groups. Both use the same pinned throwaway fixture and
secret masking as the full recording.

The turn group records one named transcript per fact, with supporting captures
for branch tips, tree pages and rewritten commit parents. Its isolated `turn`
repository has two dispatch-only workflows to test both run filters, three
runs across a page, and a branch moved during a dispatched job. Each workflow
has two inline host-shell jobs: one passes and one fails in a workflow step.
Two declared inputs are echoed and read through the passing job's log: a word
and two test ids, each followed by LF. A base64 echo checks the multi-line value
including its final LF. The same dispatch sends an undeclared input, whose
value must not reach the job. The group also
records rerun attempts, fast-forward-only merges, rebase updates, status words
and links, and root/directory tree paging in git order. A public bare clone of
only the throwaway repository supplies an independent root-tree id. Without
`--runner`, this group's facts are unchecked.

The artifact captures record the pin listing a run's artifacts by name,
an absent name returning an empty array, and an unknown run returning 404.
An inline host-shell step uses Python's standard library to create, upload and
finalize two artifacts through `ACTIONS_RUNTIME_URL`, with the job's runtime
token kept out of arguments and logs. It downloads no action or container.
The download is a direct 200 ZIP containing one deflated `failed.txt`, with a
signed data descriptor. The artifact listing carries no commit; the supporting
run read supplies `commit_sha`. `facts.txt` names the seven recorded facts.

`--dispatch-inputs` records the two input facts and seven artifact facts without
the API, CLI or delivery groups. It runs the Actions and turn fixtures so the
resource ids keep their ordinary recording order; only those nine fact lines
are written. It requires the pinned runner:

```sh
cargo run -p forgejo-conformance -- --dispatch-inputs \
  --forgejo <absolute path to the pinned Forgejo> \
  --runner <absolute path to the pinned runner> \
  --scratch target/forgejo-conformance/dispatch-inputs --out target/dispatch-inputs-recording
```

Copy back only these new input captures (including
`actions-dispatch-inputs-with-undeclared-name`) and the artifact captures into
`skein/testing/skein-forge-conformance/transcripts/`, and merge only their fact
lines into `facts.txt` here. Retain every other group's bytes.

`--migrate` records copies and repository deletion alone, on two fresh loopback
instances and a loopback HTTP proxy. The destination enables local migrations;
the source keeps `ALLOW_LOCALNETWORKS` off. Both use `Settings::small()` and
`OFFLINE_MODE = true`. Forgejo 17 also refuses unencrypted source transports:
the mode records that refusal first, then appends `ALLOW_UNENCRYPTED = true`
to these disposable instances without reading their credential-bearing config.
It changes no deployed instance or shared fixture settings.

```sh
cargo run -p forgejo-conformance -- --migrate \
  --forgejo <absolute path to the pinned Forgejo> \
  --scratch target/migrate --out target/migrate-recording
```

The pinned release binary may be fetched into ignored `target/pins` for this
recording; verify its digest against `skein-forge/src/forgejo/pin.rs`.
No source request leaves loopback. The proxy holds upload-pack's response while
the mode reads a migration in flight, kills and restarts the destination,
disconnects its client, or deletes its repository. Live deletion also checks
that the name can be copied again after releasing the stalled migration.

This mode writes only `setup-migrate-*` and `setup-repository-delete*` captures
and its own fact lines. Add those directories to
`skein/testing/skein-forge-conformance/transcripts/` and merge those lines into
`facts.txt` here; retain every other group's bytes. A `fails` fact records Forgejo's differing
behavior and does not fail the recording command. Setup or secret-scan errors
do fail the command. Without `--runner` the workflow-directory fact is
`unchecked`; with the pinned runner it pushes a change to a copy containing
both workflow directories and checks that only the Forgejo workflow runs.

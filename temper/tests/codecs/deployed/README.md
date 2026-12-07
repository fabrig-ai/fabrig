# Deployed schema texts

These texts are verbatim `git show <build>:<path>` output. Nothing rewrites them.

The floor bridge, `3d1c717d379e7987fb088a3756d937079bd8e074`, is where F0 settled every value.
Dev.fabrig.ai ran `13efa774615022299aea9ed57b2577df517494ad`, whose layouts its store may still hold.
The build dev.fabrig.ai runs is `050b8fe3d20e4a1c35676634170931b8d461eda9`.

Each build's `inventory.txt` records its full commit, then the family,
version, path and SHA-256 for every current crate schema in that commit.
Take the names and versions from `git grep '^family ' <build> -- '*/crates/*/schema/*.schema' ':!*/schema/kept/*'`
and hash the bytes from `git show <build>:<path>`. The layout checks use
this inventory to verify the kept texts when the checkout has no Git history.
`temper-worker-wire` is in all three inventories as a wire schema, but only
050b8fe3d20e registered the job spec's layout, so only it keeps a copy of the text.

The table lists the kept file and its source path at each build:

| Family | Floor bridge and earlier build: file ← source path | Running build: file ← source path |
|---|---|---|
| `jig-accounts` | `jig-accounts-v1.schema` ← `jig/crates/jig-protocol-accounts/schema/moved-v1.schema` | `jig-accounts-v1.schema` ← `jig/crates/jig-protocol-accounts-codec/schema/moved-v1.schema` |
| `jig-client-view-records` | `jig-client-view-records-v1.schema` ← `jig/crates/jig-client-view/schema/records-v1.schema` | `jig-client-view-records-v1.schema` ← `jig/crates/jig-client-view-codec/schema/records-v1.schema` |
| `jig-store-accounts` | `jig-store-accounts-v2.schema` ← `jig/crates/jig-protocol-store/schema/accounts-v2.schema` | `jig-store-accounts-v2.schema` ← `jig/crates/jig-protocol-store-families/schema/accounts-v2.schema` |
| `jig-store-component` | `jig-store-component-v3.schema` ← `jig/crates/jig-protocol-store/schema/component-v3.schema` | `jig-store-component-v3.schema` ← `jig/crates/jig-protocol-store-families/schema/component-v3.schema` |
| `jig-store-core` | `jig-store-core-v6.schema` ← `jig/crates/jig-protocol-store/schema/core-v6.schema` | `jig-store-core-v6.schema` ← `jig/crates/jig-protocol-store-core/schema/core-v6.schema` |
| `jig-store-notes` | `jig-store-notes-v1.schema` ← `jig/crates/jig-protocol-store/schema/notes-v1.schema` | `jig-store-notes-v1.schema` ← `jig/crates/jig-protocol-store-families/schema/notes-v1.schema` |
| `jig-store-openings` | `jig-store-openings-v1.schema` ← `jig/crates/jig-protocol-store/schema/openings-v1.schema` | `jig-store-openings-v3.schema` ← `jig/crates/jig-protocol-store-families/schema/openings-v3.schema` |
| `jig-store-people` | `jig-store-people-v17.schema` ← `jig/crates/jig-protocol-store/schema/people-v17.schema` | `jig-store-people-v17.schema` ← `jig/crates/jig-protocol-store-people/schema/people-v17.schema` |
| `jig-store-registry` | `jig-store-registry-v1.schema` ← `jig/crates/jig-protocol-store/schema/registry-v1.schema` | `jig-store-registry-v1.schema` ← `jig/crates/jig-protocol-store-families/schema/registry-v1.schema` |
| `jig-store-secrets` | `jig-store-secrets-v1.schema` ← `jig/crates/jig-protocol-store/schema/secrets-v1.schema` | `jig-store-secrets-v1.schema` ← `jig/crates/jig-protocol-store-families/schema/secrets-v1.schema` |
| `jig-store-settings` | `jig-store-settings-v3.schema` ← `jig/crates/jig-protocol-store/schema/settings-v3.schema` | `jig-store-settings-v3.schema` ← `jig/crates/jig-protocol-store-settings/schema/settings-v3.schema` |
| `jig-store-tasks` | `jig-store-tasks-v13.schema` ← `jig/crates/jig-protocol-store/schema/tasks-v13.schema` | `jig-store-tasks-v13.schema` ← `jig/crates/jig-protocol-store-tasks/schema/tasks-v13.schema` |
| `skein-oauth` | `skein-oauth-v3.schema` ← `skein/crates/skein-oauth/schema/oauth-v3.schema` | `skein-oauth-v3.schema` ← `skein/crates/skein-oauth-codec/schema/oauth-v3.schema` |
| `smith-transcript` | `smith-transcript-v7.schema` ← `smith/crates/smith-transcript/schema/transcript-v7.schema` | `smith-transcript-v8.schema` ← `smith/crates/smith-transcript/schema/transcript-v8.schema` |
| `temper-secrets` | `temper-secrets-v1.schema` ← `temper/crates/temper-protocol-records/schema/secrets-v1.schema` | `temper-secrets-v1.schema` ← `temper/crates/temper-protocol-records/schema/secrets-v1.schema` |
| `temper-store` | `temper-store-v25.schema` ← `temper/crates/temper-protocol-store/schema/store-v25.schema` | `temper-store-v25.schema` ← `temper/crates/temper-protocol-store-codec/schema/store-v25.schema` |
| `temper-worker-wire` |  —  | `temper-worker-wire-v12.schema` ← `temper/crates/temper-protocol-worker-wire/schema/worker-wire-v1.schema` |

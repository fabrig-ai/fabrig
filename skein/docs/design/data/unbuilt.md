# skein's data: unbuilt

What the data area's old documents asked for that the code does not build, one item a line, with the document it came from.

- A fuzz target for skein-json's tokenizer and collector, run on a nightly toolchain beside the fuzzy suite (json.md and json.status.md).
- Several JSON documents in one stream, concatenated or as JSON lines, for the user that needs them (json.md).
- skein-forge-conformance's `Json::parse` and skein-throwaway-forgejo's `value` taking one whole buffer through `parse`, rather than appending it to an `Intake` and pumping a `Collector` by hand (json.md and json.status.md).
- skein-kv's world running commits, loads and snapshots against a model map on the simulated disk, crashing at every operation and sync boundary, then recovering by a load, with the referee that the recovered map is the last acknowledged commit or that plus a whole uncertain one; today the model-map sweep uses `Store::memory` and the disk sweeps read the model back by `Get` (kv.md and kv.status.md).
- Commits racing a skein-kv snapshot at every chunk, not only after the first (kv.md and kv.status.md).
- The skein-kv test over the real ring reading the reopened store's value back, beside its commit number (kv.md and kv.status.md).
- A failed create or directory sync of a new skein-kv log segment answering the queued commits `Failed` and recovering from the disk, rather than ending the store as a failed start does, with no event (kv.md and kv.status.md).
- A skein-kv restart's transient heap within one read and the snapshot chunk or frame being applied, as the user asked on 11-03, rather than the read's copies and the decoded rows beside them (kv.md and kv.status.md).
- skein-kv's snapshot peak measured over the whole world, as kv-pay-per-use measures, as the user asked on 11-04, rather than around the store's `fire` alone (kv.md and kv.status.md).
- skein-kv's `store.rs` and `store/compaction.rs` cut to near 1,490 lines between them, as the user asked on 11-04 (kv.md and kv.status.md).
- Several skein-kv stores sharing one sync (kv.md).
- Payload logs' io on a file driver of their own, so that a log's read never waits behind a snapshot's write (kv.md).
- Payload logs' bytes counted in skein-kv's census (kv.md).
- skein-kv reads at one commit across pages, for a consistent view of many (kv.md).
- skein-kv's `Load` in reverse key order, where reversed keys do not serve (kv.md).
- The simulator failing a file's `Close`, beside `io_error`, so that a test reaches a segment rollover's `Close` answered `Failed` (kv.md).
- A deployment's budgets: a configured ceiling on its memory and its store from which skein-kv's `Limits` are derived (kv.md).
- skein-kv past memory: retention first, then values on disk, keys in memory with where their values lie, values read by offset, compaction in place of snapshots and the index rebuilt at start from hint files, `Get` and `Load` answering after their reads (kv.md).
- One owner of the CRC-32 for skein-forge's ZIP reader and the fake forge's ZIP writer, skein-deflate's `gzip` module, in place of the copies each keeps (gzip.md).
- Question: whether skein-kv takes redb over the loop, a virtual file in memory with a persistence machine replaying redb's storage calls, as its way past memory, after retention and values on disk (redb.md and redb.status.md).

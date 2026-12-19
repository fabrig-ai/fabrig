# skein's runtime: unbuilt

Work the runtime area's old documents and the component-kit draft asked for that the code
doesn't build yet, one item a line, each naming its source; the map is
[README.md](README.md).

- `Slab::get2_mut`, looking up two entities of a slab at once for the rare step that needs both, and failing on equal handles; from lib.md and its status file.
- The request table's three lifecycles (sending, keeping, progress) written as one small handler per cell with exhaustive matches, as the programming model's state rule asks, where its methods now assign cells in their own arms and compare `Keeping` with `==` and `!=`; from lib.md's status file.
- temper's hand-written calendars (in its client and tool crates) moved onto lib's `Wall::civil` and `Civil`, and its hand-set token tags onto `Token::tagged`; from lib.md.
- A carrier prints lengths, crate by crate: what still derives `Debug` over the bytes it carries (skein-io's stream, pipe and kernel bytes; lib's `stream::Down`, `stream::Up`, `Intake` and `Writer`; skein-kv's values; skein-oauth's `Json`; jig's bodies; skein-channel's refusal text and `FrameWriter`; skein-http's `sse::Dispatch`, `sse::Outgoing` and its event-stream reader and writer) prints lengths instead, the stream's records and `Intake` first, since every head, body and frame passes through them; from lib-bytes.md, lib.md and lib-bytes.md's status file.
- Widening through `length::usize_of` and `len_u64` everywhere: the `usize::try_from(limit).expect(..)` the schema compiler prints, `skein-fake-checkout`'s two `u64::try_from` lengths, and the step code that writes `usize::try_from(..)` over a `u32` or a `u64` without `.expect(..)`, skein-kv's frames and snapshots among them; from lib-bytes.md's status file and lib.md.
- Question: whether `usize_of` should also take a `u32` widened through `.ok()`, `?` or `is_err`, which can never fail; from lib.md.
- Question: decoders' remaining allocation, scalar read and scalar write costs, which need a different entrance and allocation contract from lists grown as filled; the default keeps them, with no change to wire bytes, bounds or errors, until a profile supports the change; from lib.md.
- `Stat`'s group, inode and times, beside the tree's metadata records by name that io's `unbuilt.md` lists; from kernel-files.md, kernel.md and their status files.
- A service that starts trees opening its own cgroup at startup: the `0::` line of `/proc/self/cgroup` beneath a cgroup v2 `/sys/fs/cgroup` mounted with `nsdelegate`, adopted by io, and refusing to start without them, or when its maps need `newuidmap` under `no_new_privs`; from shell-startup.md and its status file.
- Question: fixed files, which change what an `Fd` names (a slot in the ring's table, not a descriptor), decided once measured; from kernel.md.
- Question: whether Linux's no-follow opens and startup reads pass the system's own links, as macOS's do (`/var/run -> /run`); the default is no, Linux's refusing every link; from kernel.md.
- The ring's deferred optimisations, each measured first and behind the same records: multishot accept and receive with a provided-buffer ring, registered buffers, zero-copy send, linked operations, exact-size receives for a fill demand, shared immutable buffers for large values sent to many readers, batched submits, kernel TLS, and in the readiness backend a descriptor's interest kept for its life, edge-triggered; from shell.md.
- `linux`'s and `darwin`'s identical `process::fd` and `files::truncate` living once in `posix`; from shell.md, readiness.md and readiness.md's status file.
- The Darwin check before landing: clippy for `aarch64-apple-darwin` in a gate step, where the toolchain installs only `wasm32-unknown-unknown` and Darwin's adapters are first compiled on the macOS runner; from shell.md's status file.
- The Darwin arms seen to run: skein's suites on a macOS runner, the kqueue parent-death watcher, macOS's `ENOPROTOOPT` answer to `SO_ACCEPTCONN`, and temper's story green on the macOS workflow; from shell.md, shell-startup.md and their status files.
- The real loop in CI, on a kernel at the floor with io_uring allowed by the CI's container profile; from shell.md.
- Each service that leaves the ring saying `<service>: kernel: <chosen>` once on standard error at startup, as skein's echo and UI server do, temper's services among them; from readiness.md.
- temper's engine and fetch services saying a trust bundle's malformed-block counts at startup, as smith's agent does; from shell-startup.md and its status file.
- Question: whether a consumer that would start every program through the macOS parent-death watcher takes it before a macOS run has shown it; the default is no; from shell.md.
- Question: which of the address and leak sanitizers the real loop runs under, since Miri cannot run the ring; from shell.md.
- Question: whether a hashed certificate directory (`SSL_CERT_DIR`) on a machine with no bundle file is read as its trust roots, or refused as today; from shell.md.
- Question: whether the kit makes an inherited listener non-blocking under the readiness backend, which makes it so for every process that shares it; from shell.md and readiness.md.
- Question: whether the shell restores a terminal's modes before the process stops on `SIGTSTP` and sets them again on `SIGCONT`; from shell.md.
- Question: whether anything reads a socket's listening state on macOS another way, such as `TCP_CONNECTION_INFO`; the default is no; from shell.md.
- Question: whether a gate step refuses a service that names `skein_shell::keeper`, the harnesses' fence; the default is no; from shell.md.
- The remaining `io::resume` call sites outside skein-io (about 30, in temper's shells, hosts and tests) moved onto `skein_io::stage`, each checking the kernel's submission room before it takes work; from the component-kit draft.
- Private copies of lib's primitives moved onto lib, such as temper-client-domain-pages's own `earliest`; from the component-kit draft.
- Question: the forwarding `Host` that would shrink test dispatchers to one accessor each: a generic `impl Host for Box<H>` as a documented exception, a concrete delegate type, or leaving the dispatchers; no option is taken; from the component-kit draft and its status file.
- Question: a component-kit role in the programming model, for shared mechanism between lib and the components (the io stage, later the shared transport), which changes the code's rules and is the user's to decide; from the component-kit draft and its status file.

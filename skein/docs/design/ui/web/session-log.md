Contract: the playground's session log, a stored text; a native replay of another build and a later version read the logs pages kept.

# The session log

A playground's page keeps a log of a visit, and offers it as a file on a failure or when its
frame asks; it is never sent anywhere. A native test replays it (`skein-playground`'s
`replay`) over the application's composition. `skein-ui-web`'s `log` writes and reads it.

## 1. What it records

- **The world is a function of** its build, its seed, its start (the wall at its start) and
  each input with its stamp, the step and the instant at which it entered. The page draws the
  seed and reads the wall at a visit's start and gives both to the worker in the start
  message.
- **The page keeps the log** in its memory, not the worker's, so a worker's panic leaves it
  whole: each input it sent, with the stamp the worker answered, and a digest of what the world
  said between two inputs: its fetch reports in their order and the lines it printed in
  theirs, folded apart, and its stop. Never its clock, whose messages depend on the pace. How
  a slice interleaves reports and lines is not checked, only each stream's order.
- **Each stamp keeps the oldest input the page sent that has no stamp yet;** a stamp with no
  input waiting panics.
- **Its end,** offered while the visit runs, is the last moment the page heard: before the
  first clock or kept stamp, step 0 and instant 0, with the digest of nothing; after a clock,
  that clock's step and instant and what was said from the last input through it; after a
  stamp, the stamp's step and instant and the digest of nothing, since what was said before
  it is in the stamp's own line. A replay runs to that moment and checks it there.
- **Bounded** in bytes of text, the application's parameter: a log never holds more, and once
  an input's line or the end it would need does not fit, the log ends `cut`, keeping no input
  past it.

## 2. The text, version 2

Lines of printable ASCII (space to `~`), each ending in a newline; fields apart by one space,
in the order given, `name=value`; numbers in decimal with no leading zero; bytes in base64, the
standard alphabet with padding, the empty bytes as nothing; a digest as 64 lowercase hex
digits. Anything else refuses the log, naming its line.

```
skein-playground-log 2 build=<build> seed=<u64> start=<wall ns>
input step=<u64> instant=<ns> said=<digest> <input>
...
end step=<u64> instant=<ns> said=<digest>       or: cut
```

- **The first line:** the format's name and its version; the build, the bundle's digest
  directory's name, or `-` for a log kept natively; the seed; the start, the wall at the
  visit's start in nanoseconds. Another name refuses the log as no log; a version other than
  2 is refused, naming it.
- **An input's line:** its stamp, the digest of what the world said since the input before
  (since the start, for the first), and the input:
  - `exchange id=<u32> method=<bytes> path=<bytes> bound=<u32> body=<bytes>
    cache=<browser|no-store> keep=<count>`, then ` name=<bytes>` for each header name the
    exchange keeps of its answer, `<count>` of them, then ` header=<name bytes>:<value bytes>`
    for each header it sends, in order; its method, kept names and headers are UTF-8;
  - `abandon id=<u32>`;
  - `open path=<bytes> bound=<u32>`, then its headers as an exchange's;
  - `close`; `read-on`.
- **The last line,** and nothing after it: `end`, the log's end (1), and the digest of what the
  world said from the last input up to it; or `cut`, when the log reached its bound, a replay
  running to the last input kept. A log without one is refused.
- **What the world said, as a digest:** SHA-256 over 65 bytes: the SHA-256 of its fetch
  reports' lines, the SHA-256 of its printed lines' lines, and a byte, 1 when the world
  stopped and 0 otherwise. Each line ends in a newline. A report's:
  - `answered id=<u32> status=<u16> body=<bytes>`, then ` header=<name bytes>:<value bytes>`
    for each header kept, in order;
  - `failed id=<u32>`, which an exchange read in pieces also prints for its opening, its
    pieces and its end, since the visitor reads none in pieces;
  - `opened`, `refused status=<u16>`, `piece bytes=<bytes>`, `ended`, `let-go`.

  A printed line's: `output` or `error`, then ` process=<bytes> line=<bytes>`.
- **The texts are the log's own,** under its version, never the bridge's unversioned
  encoding, so a kept log's digests stand while the bridge changes.

## 3. Its replay

- **Each input enters** when the world's step count reaches its stamp's, at its instant; the
  replay steps the world as the slices do, so its step count at each moment is the browser's.
- **The build named** is the bundle's, which a native replay has not: a replay of another
  build goes on, the digests deciding, and a failure names the build the log came from.
- **A difference** fails the replay at its line: a stamp's step reached at another instant, or
  its instant passed before its step, or a digest that differs.
- **A change that makes a kept log's replay differ** is a new log, recorded again, or a
  finding. A change to this text is a new version.

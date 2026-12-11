# wire: status

2026-12-11. Where the tree's code lags or departs from [wire.md](wire.md).

- **Not yet:** 2, *An opening on a stream the engine doesn't hold*, and
  2.2's batch parts: the component refuses such an opening unknown,
  which the client takes as the watch's end, never asking it again
  [in flight: change 39825].
- **Not yet:** 2, *An opening on a stream the engine doesn't hold*, for
  an opening already awaiting the core when its stream closes: the
  component still refuses it unknown, which the client takes as the
  watch's end [in flight: change 39851].

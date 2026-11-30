# Flows: acceptance cases

The cases of [`../diagrams.md`](../diagrams.md), section 8: for each,
the Markdown a model writes and what skein-ui must make of it, exactly.
The tests read the cases from the packages that own them. The preview
stays here to show the look.

- A case's `.md` file: the fenced block, as an agent writes it.
- Its `.W.svg` files: the scene skein-ui's web mapping prints for it
  in a box `W` pixels wide (`../../ui/web/svg.md`, section 1), byte for
  byte, but the final newline.
- Its `.fallback.txt` file: the drawing's name on its first line, empty
  for none, and its fallback's words on the second.
- `preview.html`: the scenes styled with temper's look, to see them.

The cases:

- `how-hello-works`: the configuring chat's flow, left to right. Its
  [block](../../../../testing/skein-ui-fixtures/src/flow/how-hello-works.md)
  and [640-pixel SVG](../../../../testing/skein-ui-fixtures/src/flow/how-hello-works.640.svg)
  (left to right) are shared in `skein-ui-fixtures`. At 600 pixels left
  to right does not fit: `skein-ui-web` keeps the
  [top-to-bottom SVG](../../../../crates/skein-ui-web/src/tests/golden/how-hello-works.600.svg)
  with its goldens. At 240 neither fits, and the drawing code returns
  false, so the [fallback](../../../../crates/skein-ui/src/tests/flow/how-hello-works.fallback.txt)
  in `skein-ui`'s flow tests shows.
- `review`: written top to bottom, drawn so at 400 pixels, with no
  captions and no name. Its [block](../../../../testing/skein-ui-fixtures/src/flow/review.md)
  is in `skein-ui-fixtures`, its [SVG](../../../../crates/skein-ui-web/src/tests/golden/review.400.svg)
  in `skein-ui-web`'s goldens, and its
  [fallback](../../../../crates/skein-ui/src/tests/flow/review.fallback.txt)
  in `skein-ui`'s flow tests.
- [`stays-code.md`](../../../../crates/skein-ui/src/tests/flow/stays-code.md),
  in `skein-ui`'s flow tests: a flow that branches, past the first subset
  (`../diagrams.md`, section 2), stays fenced code.

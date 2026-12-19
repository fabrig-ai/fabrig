Contract: a bundle's files, the page's markers and the placeholder's markup, and how a server serves a bundle; applications' pages, placeholders and servers are written against it.

# A bundle and serving it

`skein-ui-bundle` writes a bundle; an application gives it its page or its placeholder, and
any server, skein's or another's, serves it. How the bundler is built and the module compiled
is the [map](README.md)'s.

## 1. The bundle

- **A directory, written whole:** `index.html`, the page, and beside it one directory named by
  the digest of everything in it. The same inputs give the same bundle, byte for byte; a change
  to any file in the directory gives another digest, and so another directory.
- **The digest:** SHA-256 over each file of the directory in the order of their paths, each
  as its path's bytes, a zero byte, its length as eight little-endian bytes, and its bytes;
  the name is its first 16 lowercase hex digits.
- **The digest directory holds:**
  - `boot.js`, the starter (2), or the loader where the page has a placeholder (3);
  - `<name>.js`, `<name>_bg.wasm` and `snippets/`: the glue, the module and the modules the
    glue imports, `<name>` the application's;
  - `skein-ui.css`, then each given stylesheet by its file name; the placeholder's stylesheet,
    by its file name, where the application gives one;
  - `pictures/<owner prefix>/`, each owner's pictures, so two owners' never clash;
  - `files/`, the application's files;
  - with a worker: `boot-worker.js`, `<worker>.js` and `<worker>_bg.wasm`, its snippets in
    `snippets/` beside the page's, one the page's glue holds at the same path with the same
    bytes kept once;
  - beside each `.wasm`, `.js`, `.css` and `.svg` among them, `NAME.gz`, its compressed form,
    unless the application turns the forms off.
- **A compressed form** is `NAME` as one gzip member (RFC 1952), its header holding no time and
  no name, so that the same inputs give the same bytes.
- **Only the closed list of types** (4): an input whose extension is not in it refuses the
  bundle, naming it, as do a stylesheet named `skein-ui.css`, two files of one name and a
  worker or a snippet that clashes with the page's. `.gz` is not in the list, so the only
  `.gz` files are those the bundler wrote.
- **Relative within, absolute from the page:** the starter, the glue, the module and the
  snippets reference each other relatively, so the directory is whole under any prefix. The
  page names the directory by absolute path, `<prefix><digest>/`, the prefix a path of one
  segment or more with one leading and one trailing `/` (`/static/`). The parts find the
  directory as that of the page's module script whose `src` ends `/boot.js`, and address
  pictures (`<prefix><digest>/pictures/<owner prefix>/<file>`) and the worker's starter under
  it.

## 2. The page

- **The bundler's page:** `<html lang="en">`; `<meta charset="utf-8">`; the viewport
  `width=device-width, initial-scale=1, viewport-fit=cover`; a title, the words the application
  gives, else its name; `skein-ui.css` then the application's stylesheets by
  `<link rel="stylesheet">`; `boot.js` as `<script type="module">` by `src`; an empty
  `<div id="app">`, the mount element; and a `<noscript>` holding the words the application
  gives.
- **An application's own page** is copied as bytes, the bundler reading no HTML, each `{bundle}`
  replaced by `<prefix><digest>/`. Its references to the starter and the stylesheets go through
  the marker; a page without it is refused, naming it.
- **The starter,** `boot.js`, without a placeholder: `import init from "./<name>.js";` and
  `init();`, passing nothing; `boot-worker.js` the same for `<worker>`.

## 3. The placeholder

A first paint that needs no script, for an application whose module takes a while to arrive.
The application gives a markup and its stylesheet, both or neither.

- **The bundler's page with a placeholder:** its head holds what the page's does up to the
  title, then the placeholder's stylesheet and the loader, nothing else; the loader adds the
  other stylesheets. Its body holds `<div id="app"></div>`, then the markup, copied as bytes,
  its `{noscript}` replaced by the `<noscript>`; a markup without the marker is refused,
  naming it. An own page with a placeholder holds `{placeholder}` where that markup goes;
  one without it is refused, naming it.
- **What the loader finds in the markup:** `#boot`, holding a `progress`, `#boot-line`,
  `#boot-note` and a hidden `button`; and on `#boot` the words, as data attributes:
  `data-figure` and `data-dropped` hold `{got}` and `{total}`, `data-left` holds `{left}`,
  `data-seconds` and `data-minutes` hold `{n}`, `data-answered` holds `{status}`;
  `data-keeps`, `data-waiting`, `data-starting`, `data-failed`, `data-silent`, `data-no-wasm`
  and `data-no-start` are words.
- **What the loader sets,** for the markup's stylesheet to show: the `progress`'s value, the
  fraction of bytes in; `data-state="start"` on `#boot` once every byte is in, and
  `data-state="failed"` on a failure, the button shown, which reloads; at the hand-over, the
  class `out` and `inert` on `#boot`, which goes 200 ms later. It hands over at the first node
  under `#app`, or, with a worker, once the page sets `data-bundle-ready` on `#app`.
- **With a worker and compressed forms,** where the browser has `DecompressionStream`, the
  loader asks for each module's `NAME.gz` by its own address and decompresses it itself, and
  passes the compiled worker module to each new worker.

## 4. Serving a bundle

The contract any server keeps that serves a bundle, whatever else it serves. The UI example's
server keeps it over skein's HTTP, in code an application's server may copy.

- **Under the prefix, the bundle alone:** each file of the digest directory at
  `<prefix><digest>/<its path>`, with `Cache-Control: public, max-age=31536000, immutable`;
  any other path under the prefix, another digest's among them, not found.
- **The page,** at every GET of a path the application does not reserve (its exchanges', its
  stream's, its root files', its own routes'), with an `ETag`, a digest of its bytes, and
  `Cache-Control: no-cache`, a matching `If-None-Match` answered `304`; **a root file** the
  application names (`/favicon.ico`, `/robots.txt`), one of the bundle's `files/`, cached as
  the page is. So a repeat load revalidates the page alone, and a page always loads one
  coherent bundle: it names one digest directory, whose files never change under their paths.
- **Each file's type** comes from the closed list, by its extension: `.html` as
  `text/html; charset=utf-8`, `.js` as `text/javascript`, `.wasm` as `application/wasm`,
  `.css` as `text/css`, `.svg` as `image/svg+xml`, `.png` as `image/png`, `.webp` as
  `image/webp`, `.ico` as `image/x-icon`, `.woff2` as `font/woff2`, `.txt` as
  `text/plain; charset=utf-8`, `.webmanifest` as `application/manifest+json`; with
  `X-Content-Type-Options: nosniff` on every answer.
- **A compressed answer:** where a file has its `NAME.gz` and the request's `Accept-Encoding`
  takes gzip, the answer's body is `NAME.gz`, with `Content-Encoding: gzip` and `NAME`'s type;
  where it doesn't, or the field is absent, `NAME`. Both say `Vary: Accept-Encoding`. A server
  holds the two forms as it likes; decoded, the one equals the other. The page and a root file
  are never compressed. `NAME.gz` has no address of its own, save the modules' that a loader
  with a worker asks for (3), which a server of such a bundle answers as files of it.
- **The strict policy the parts run under:** they and the bundle need no more than
  `Content-Security-Policy: script-src 'self' 'wasm-unsafe-eval'; style-src 'self'`, with
  nothing inline: no inline script or style, no `style` attribute, no `eval`, no nonce or hash.
  The example's server sends, on every answer, the policy an application's server starts from:
  `default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self';
  font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none';
  frame-ancestors 'none'`. A server of a bundle with a worker adds `worker-src 'self'`. What a
  server adds for its own data (an image's `https` address needs its origin in `img-src`) is
  its own; `script-src` and `style-src` take nothing more.

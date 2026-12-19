Contract: what temper's clients' listener answers at each path, and the security policy on every page it serves; every browser that opens temper, the bundle that must run under that policy, and the handed HTML reader's sandbox depend on it.

# Serving the browser

The routes and headers are `temper-engine-service-component`'s (its
`clients` module, `policy` holding the page's policy). How the page and
its bundle are built and held is the map's ([`README.md`](README.md)).

- **The routes of the clients' listener,** temper's, in this order,
  over jig's mapping (jig's `protocol/browser/serving.md`) and
  skein's serving of a bundle (skein's `ui/web/bundle.md`):
  1. what jig's default mapping claims, under `/jig`, to jig's clients'
     component: every request there but a `GET` of the printed link's
     route, which the mapping leaves to the page, answered with the
     page's policy and `Referrer-Policy: no-referrer` (jig's
     `protocol/browser/serving.md`, 1.1 and 1.2);
  2. with no bundle, the configuration naming none (`null`) and the
     binary built without its own, a `GET` of any other path but
     under `/bundle/` and `/robots.txt`, the printed link's route and
     its page, `/sign-in`, among them, answers `200` temper's page for no bundle, every other
     request not found. The page is
     fixed HTML in the binary, under the page's policy, with no script,
     style or picture: the level-1 heading "temper", then "This temper
     was built without its browser client.", "Open the link in a
     terminal with temper-box open DIRECTORY LINK." and "To serve the
     browser, build temper with the wasm32-unknown-unknown target, or
     name a bundle's directory in application.clients.bundle, and
     restart temper.";
  3. a request other than `GET`: `405`;
  4. `/bundle/<digest>/…`: the bundle's files, immutable, each in the
     form the request takes (skein's `ui/web/bundle.md`, 4); any other path
     under `/bundle/`: not found;
  5. `/robots.txt`, the bundle's one root file (skein's `ui/web/README.md`,
     3.3, step 5; jig's `protocol/browser/serving.md`, section 1), disallowing
     every path;
  6. `/sw.js` and `/manifest.webmanifest`, temper's two root files,
     fixed in its binary, `no-cache`: the service worker,
     `Content-Type: text/javascript`, and the web app's manifest,
     `application/manifest+json`;
  7. any other `GET`, the printed link's route and its page,
     `/sign-in`, among them: the page,
     with its ETag and `no-cache`, and `304` on a matching
     `If-None-Match` (skein's `ui/web/bundle.md`, 4).
- **The page's metas,** made into the bundle's page at start, before
  its `</head>` and before its ETag is taken: `temper-sign-in`; then, when the command that serves
  was given `--record`, `<meta
  name="temper-record" content="on">`, so that the ordinary application shell
  records from its load, in each person's own
  browser, signed in or not; and the forges' `temper-forge-sign-in`
  metas, made once their records load. Without `--record` the page
  has no `temper-record` meta. Nothing of a recording reaches the
  deployment.
- **The page's policy,** on every answer temper gives except the trusted reader below: jig's reference
  policy as it stands (jig's `protocol/browser/serving.md`, 1.1): `default-src 'none';
  script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src
  'self'; font-src 'self'; connect-src 'self'; base-uri 'none';
  form-action 'none'; frame-ancestors 'none'`, and temper's two
  sources beside it, `worker-src 'self'; manifest-src 'self'`, for its
  root files, with `nosniff`,
  `Cross-Origin-Opener-Policy: same-origin`,
  `Cross-Origin-Resource-Policy: same-origin` and `Referrer-Policy:
  no-referrer`. skein-http's own refusals, `400`, `413` and `431`, given
  before temper sees the request, carry none: they hold no page to frame
  or sniff. temper adds no origin: no font, picture or script from
  elsewhere.
- **The trusted preview reader** (`handed-preview.md`): only on a valid preview address recognized by the startup route (`addresses.md`), and only when the served bundle declares that reader in its trusted page, admit the sandboxed inline child and its embedded styles and raster data. Make only the necessary frame, style and image policy exceptions; do not extend script, connection or navigation authority. Keep all other headers. This selects the page response and its matching `304` identically, not a file read. An invalid path, ordinary page, unmarked bundle, no-bundle explanation, bundle asset, playground or other answer gets no exception, including on revalidation. Neither the GET nor its headers depend on file existence, name or access.
- **jig's example guards, as they are:** the
  Host allow-list holding the listener's own address; a cookie without
  jig's browser header refused.

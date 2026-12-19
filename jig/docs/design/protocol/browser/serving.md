Contract: how jig's default HTTP mapping and its reference server answer a browser (the page's policy, the mapping's answer headers, the example guards and their refusals) and where jig's promise stops; browsers, applications that mount jig's mapping or copy its policy, and the attack stories they run depend on it.

# The browser's layer: serving and its guards

The area's map is [`README.md`](README.md); signing in and out is
[`sign-in.md`](sign-in.md).

## What the application's server serves

jig serves nothing of its own from an origin: the application's server
serves it all, from the clients' listener it owns. jig's shared server
and bundle helpers, in `jig-protocol-engine-clients-http`'s `server` and
`bundle` modules, carry what serving has in common, and no route.

- **Its page and its bundle,** as skein's serving rules say a bundle is
  served ([skein's browser map](../../../../../skein/docs/design/ui/web/README.md)):
  under its bundle's prefix, the digest directory immutable; its page at
  every GET of a path it does not reserve, revalidated by its `ETag`; its
  root files; each file's type from the bundle's closed list, and a
  file's compressed form where the bundle holds one and the request
  accepts it; `X-Content-Type-Options: nosniff` on every answer.
- **jig's mapping, mounted at a prefix of its own:** every path under it
  is the mapping's but a GET of the link route, `<prefix>/v1/sign-in/link`
  with or without a query, which the mapping leaves to the page
  (`claims`). The mapping's exchanges and stream answer with
  `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`. Under
  its prefix it sends no `Access-Control-` header and answers no
  preflight: a method it does not route, `OPTIONS` among them, finds no
  route.
- **Or a transport of its own,** in place of the mapping, carrying jig's
  messages to the clients' component and back, which takes over what the
  guards held.
- **Its own routes:** its API, its sign-ins, anything else.
- **jig's test application's server,** in `jig-test-service`, is the
  example: its bundle at `/bundle/`, the mapping at `/jig`, its page at
  every other GET, `robots.txt` as a root file.
- **One application per origin** is the deployment's to keep (below).

## The page's policy

The page's policy is the application's page's, sent by its server on
every answer.

- **Its floor is skein's strict policy,** what skein's parts and the
  bundle need: scripts and styles from the origin only, nothing inline,
  WebAssembly compiled only by the origin's code (`'wasm-unsafe-eval'`);
  `script-src` and `style-src` take nothing more.
- **The reference's** is `server::policy::FIELDS`
  ([`policy.rs`](../../../../crates/jig-protocol-engine-clients-http/src/server/policy.rs)),
  which jig's shared server adds to every answer that does not carry the
  field already:

  ```
  Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
  X-Content-Type-Options: nosniff
  Cross-Origin-Opener-Policy: same-origin
  Cross-Origin-Resource-Policy: same-origin
  Referrer-Policy: no-referrer
  ```

  An application copies it, and adds what its own data needs: named
  `https` origins for images, fonts, media, connections and other sites'
  pages, never a wildcard, a scheme alone or `'unsafe-*'`.
- **Frames:** `frame-ancestors 'none'` on every answer, in the reference,
  so no other site frames a page that decides; an application that
  frames its own pages names its own origin there.
- **The referrer:** at the printed link's route and at the application's
  link page, the page's address holds the secret until the sign-in part
  rewrites it, so its answer sends a policy that never sends a path to
  another origin (`link_page` gives `Referrer-Policy: no-referrer`); the
  page's own `referrer` meta or attributes set no wider one, which the
  header cannot overrule.

## The example guards

The guards that protect a browser's credential belong to the transport,
not to jig's model, so they are the application's server's. jig ships
them as example code in its mapping's engine end,
`jig-protocol-engine-clients-http`, on every request under the prefix,
before any reaches the clients' component: a refused request is answered
with nothing done.

| Guard | What the example does | Why | Instead |
|---|---|---|---|
| a `Host` allow-list | a `Host` off the list, or none, answered `421`; the list is the listener's addresses, which the application gives once it listens, and the public name it gives when it mounts the mapping, if any, matched byte for byte; the reference's is the loopback address its printed link names, with no public name | DNS rebinding: a page of another site, its name rebound to the loopback address, would reach the engine as its own origin; answered `421`, it reaches nothing. | the list it gives: its listener's addresses, and the public name of the TLS proxy in front of it |
| the required header, the content type and no CORS | a request the cookie authenticates without `Jig-Client: browser` answered `403`; a POST whose `Content-Type` is not `application/octet-stream` answered `415`; no preflight answered and no `Access-Control-` header sent | Cross-origin requests: a page of another origin can neither set the header nor send a body of the mapping's type (either would need a preflight the mapping never answers, and no form can send that type) nor, from another site, send the cookie (same-site strict), so it can neither act as the person nor sign them in by the link. Same-site is not same-origin: on one person's machine, a local server on another port of the same host is the same site, which same-site strict lets send the cookie, and only the header stops it. | its own transport, holding what they held |
| the cookie's attributes | [`sign-in.md`](sign-in.md)'s | HTTP-only keeps the credential from every script, the module's too; same-site strict, from requests another site starts; the `Path`, from every request but the mapping's; `Secure`, from plaintext: set on an exchange that came by the public name, through a TLS proxy, and left off on one that came by the listener's own address, plaintext on loopback, since not every browser keeps a secure cookie set over plaintext, loopback included. | its own sign-in, which sets the same cookie through the mapping's function |
| a referrer policy on the printed link's route | `Referrer-Policy: no-referrer` on the page the application answers at the link's route, and at its link page where it gives one | The page opened at the link's route holds the sign-in's secret in its address until the sign-in part rewrites it; a policy sending a path to another origin would send the secret with a first request to an origin the page's policy names. | `strict-origin`, the origin alone |

- **The page's policy** is the fifth guard, against injected scripts
  acting as the person and a decision tricked by a frame; it is the
  application's page's, and the reference server's example of it.
- **No switch:** the mapping takes the allow-list and nothing that turns
  a guard off. An application uses the mapping as it is, wraps it (a
  check of its own before it, a header added to its answers), or writes
  its own transport; writing its own means taking over what the guards
  held, as replacing one of skein's browser parts does, which jig's
  attack stories check, if it runs them.

## What jig promises, and where its promise stops

- **jig's promise:** a request presented with a valid credential is that
  credential's party's, and everything after is checked below the API;
  jig mints, verifies, expires and revokes the credential.
- **Where it stops:**
  - *a credential not used across sites* is the application's server's
    work, as keeping it out of its logs is: jig gives the example guards
    and attack stories, to use if they suit;
  - *a deciding act confirmed, with its facts shown,* is the
    application's, with jig's check to run if it suits;
  - *one application per origin* is each deployment's: session storage,
    `'self'` in the policy and the cookie are per origin, so two
    applications on one origin would share the small store's storage,
    each other's scripts and the sign-in, and either could act as the
    person in the other. An origin each, by host name or port.

What jig's parts hold whole, whatever value an application gives them,
is the guards above and the sign-in's rules ([`sign-in.md`](sign-in.md));
an application that writes its own in a part's place holds the rule
itself. skein's parts and bundle hold their own, with their reasons:
text never read as markup; scripts and styles from the origin only,
nothing inline; the bundle's closed list of types; an element override
keeping its node's accessible role and name; the transport's and the
inbox's invariants, on which the client's "once" rests.

| Held | Why | Instead |
|---|---|---|
| a step's client requests through skein's transport | A request that leaves before it is kept is lost or made twice after a reload. It is the client's "once", which jig owns, and which skein's transport holds for any application. | its own order for the rest of the turn; the transport replaced, the order taken with it and checked by skein's stories for a browser shell and jig's |

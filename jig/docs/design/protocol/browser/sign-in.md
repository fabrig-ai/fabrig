Contract: how a browser signs in and out through jig's default HTTP mapping (the cookie and its attributes, the browser header, the printed link's forms and the secret's handling, a service's credential shown once); browsers, people who open a printed link, and applications that print it or write their own sign-in depend on it.

# The browser's layer: signing in and out

The area's map is [`README.md`](README.md); the guards that refuse what
breaks these rules are [`serving.md`](serving.md)'s.

The cookie is the mapping's, set by its engine end,
`jig-protocol-engine-clients-http`; the browser header is added by the
client's adapter in `jig-client-shell-web`; the engine end checks both.
The sign-in part is jig's, in `jig-client-shell-web`'s `sign_in`, and the
client's own exchanges sign in and out.

- **The cookie:** `jig-sign-in=<credential>; Path=<prefix>; HttpOnly;
  SameSite=Strict; Max-Age=34560000`, the credential in unpadded URL
  base64, the prefix the one the application mounts the mapping at, the
  age 400 days, the most browsers keep; `; Secure` is added when the
  request came by the public name (`credential::cookie`). Every request
  under the prefix carries it; the module, the client and the
  application's client host never see it, since the client is signed in
  by the transport.
  - *Why:* HTTP-only keeps the credential from every script, the
    module's too; same-site strict, from requests another site starts;
    the `Path`, from every request but the mapping's; `Secure`, from
    plaintext, left off on loopback since not every browser keeps a
    secure cookie set over plaintext.
- **Which credential is a browser's:** an `Authorization: Bearer`
  credential is read before the cookie. An exchange is told to the
  clients' component as a browser's when its credential came by the
  cookie, and only then; a bearer's never is, beside the browser header
  or not.
- **The browser header,** `Jig-Client: browser`, on every request of a
  browser under the prefix, the stream's among them: one the cookie
  authenticates without it is answered `403`, with nothing done.
- **Set at a browser's sign-in:** the engine end answers a sign-in that
  carries the browser header (by the link, by a deployment's credential,
  or by an approval's take) with the cookie, and takes the credential
  out of the answer's body, so it reaches no script.
- **An approval read and decided under the cookie alone.**
  - *Why:* a program holding a person's credential as a bearer, an
    agent driving the application's command line as that person among
    them, could otherwise approve a client of its own, which would then
    hold a sign-in of the person's. A browser's cookie no script and no
    program of the person's reaches through the mapping.
  - *Instead:* its own transport, telling the component a browser's
    exchange by the same rule.
- **The printed link, opened in a browser,** through the application's
  route:
  - the clients' component gives the secret, and the application's
    startup prints the URL: under the default mapping, the link's route
    under its prefix, the secret in its query,
    `<origin><prefix>/v1/sign-in/link?secret=…`, or, where the
    application gives the mapping a link page, the same link at that
    page, `<origin><page>?secret=…`; the secret is 32 bytes in unpadded
    URL base64, and a link page is an absolute path outside the prefix,
    with no trailing `/`, query or fragment;
  - a GET of the link's route spends nothing and draws nothing: the
    mapping's engine end leaves it to the application's page, with the
    referrer policy, and the server answers its page there; the same
    link at the application's link page is answered the same way;
    - *Why:* a GET is the one request any other site can make the
      person's browser send (a link, an image), with no header of its
      own and past every guard; one that signed in, or drew a fresh link
      on a refusal, would let any page the person visits spend the
      printed link or keep drawing new ones, until the link printed
      never works.
    - *Instead:* its own page at its own route, as safe.
  - the sign-in part reads the secret from the address's `secret`, at
    the link's route or at the link's page, given to it beside the
    route, and at once rewrites the address to the application's home,
    `/` in the reference, before the client host starts. An address at
    either with no `secret` is no link. A `secret` that doesn't decode to
    32 bytes is taken as an empty one, so that a made-up link takes the
    same path as any other link not this deployment's. The client host
    then signs the client in by the link, whose exchange is the link
    route's POST, the one a native client makes, with the browser
    header; the engine end answers it signed in, the credential in the
    cookie and none in the body;
    - *Why:* left in the address, the secret stays in the tab's history
      and in what the page shows or shares, after it is spent and
      before. Taken out first, it leaves the address bar and the tab's
      history; the browser's record of visited addresses keeps it, spent
      once signed in.
    - *Instead:* its own page at its own sign-in route.
  - answered why it can't sign in, the application prints a fresh link
    if none is live, and the client is signed out, its link's view
    saying which, for the application's words. Refused, not ready or
    lost, the client is signed out as well, which the reference UI shows
    as its sign-in page, saying to open the link printed; a link not
    spent still works opened again.
- **An application's sign-in** runs on its own routes (an OAuth or
  OpenID server, a company's directory, a chat platform's identity), as
  the application's server's code: it verifies the identity, asks the
  clients' component to mint a credential for it, and sets the mapping's
  cookie with it through the engine end's function for that
  (`cookie`), so the cookie is the one the mapping reads. In a browser
  it is a navigation, which skein's transport makes after the step's
  writes; the path it comes back to is its own to check, as one path of
  its own, never another site's (a `//` or `/\` read as one) nor one of
  its reserved prefixes.
- **Signing out** is the client's exchange to the sign-out route, which
  the engine end answers, for a browser, by clearing the cookie: the
  same attributes, an empty value and `Max-Age=0` (`cleared`). Each
  sign-in loads a new page (the printed link's, before the client
  starts, or an application's sign-in by navigation), so an earlier
  page's sign-out never answers into the client of a newer sign-in.
- **A service's credential, shown once,** in the reference: in the
  sign-in part's dialog of its own, outside the tree and carrying no
  `data-node`, as selected read-only text, with a button closing it, in
  jig's words; closing it clears the text and removes the dialog. The
  part never keeps it, nor does the client.
  - *Why:* a service's credential acts as the service; kept in a tab, it
    would outlive its dialog, in storage any script of the origin reads
    and in the session's restore.
  - *Instead:* the person copies it from the dialog, which the
    application's stylesheet may restyle.

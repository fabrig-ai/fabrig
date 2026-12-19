Contract: what temper writes inside what it creates on a forge (its keys' markers) and the webhooks it accepts; the creations an earlier temper or another deployment made in a shared repository, and the hooks reconcile or a person sets up, depend on it.

# The engine's marks, and the webhooks it accepts

The forms below are temper's choices on skein's forge kit, whose marker
form, delivery signatures, events and listener are skein's
(`skein/docs/design/forge/README.md`). What the engine does with a hint
is its own and is not held here.

## The engine's marks

What the engine writes inside what it creates: keys' markers, and
nothing else. No record, outcome or page of the engine's is written into
the forge, and no call writes a label: labels are for display only, and
no decision reads one.

- **A creation's key,** at the head of an issue's body, a comment or a
  review, is a marker: its form, its decoding and its bounds are
  skein's. temper's word is `temper`, so a marker reads
  `<!-- temper:key <the key in lowercase hexadecimal> -->` and a line
  feed, then the text. An HTML comment, which Forgejo's rendering hides.
- **The key is the client's** (`effect_key`): version 1, the
  namespace's length as two bytes big-endian, the namespace, then the
  effect's identity, opaque bytes to the client. temper's namespace is
  the one the root derives from the deployment's id; its identity is its
  effect's purpose and its numbers, which the connector's top encodes.
  So the marker carries the deployment's id, and deployments that share
  a repository tell their creations apart. The key's first byte is its
  version; the marker has none of its own.
- **Decoded** as skein's kit says; a body whose marker carries another
  word has no key. Whether to believe a key is the client's: its
  version, its namespace, and whether its author is the forge's writer.
  A person who copies a marker into their own comment gives it no
  provenance.
- **Bounded.** The key is within the client's `op_bytes`, the marker
  twice its length and 21 bytes more (the word's 6 and 15), and the body
  sent the marker and the text, which `body_bytes` holds.

## Forgejo's webhooks

Forgejo's deliveries are hints: they cut polling's latency, and decide
nothing. Polling stands as it is with no webhook, and finds whatever a
delivery lost, refused or never sent told of. A Forgejo delivery reaches
the engine on loopback; a forge on another host polls alone.

- **A delivery's signature, its events and its hints** are skein's:
  how Forgejo signs a body, the events a hook subscribes to, the hint
  each makes, who caused it, and the bounds on a delivery.
- **The webhooks' listener's address,** `application.webhooks`,
  `{"listener": address}`: a socket address on loopback (in
  `127.0.0.0/8`, or `::1`), apart from the clients' listener. The
  routing hands it to the component, which takes `POST` on one path per
  forge, `/hooks/<number>`, the forge's `number`.
- **Each Forgejo forge's secret** is its `WebhookSecret` record: drawn
  and kept by a setup plan on a managed or owned forge served the
  listener, pasted with the API and git tokens on a connected one. The
  routing hands it in the forge's access only with
  `application.webhooks`, and again when a plan draws it on a connected
  forge; a forge with a secret and no listener is handed none, and polls
  alone. A forge with no secret has no path. `WebhookSecret` is
  Forgejo's alone: a GitHub forge has none.
- **Hooks are set up by reconcile, or by the person,** at
  `http://<listener>/hooks/<number>`, with the forge's secret, the
  events skein's kit subscribes to, JSON and active. A repository with
  no hook polls.
- **Not sent again.** Forgejo does not resend a failed delivery: one
  lost while `temper-box serve` is down, refused for its size or its
  signature, or never sent is found by polling.

## A GitHub App's delivery log

GitHub's deliveries are read, not received: the component's puller
reads the App's log. The engine takes no delivery from GitHub, and needs
no address GitHub can reach.

- **The App's hook** points at no listener: its address is
  `https://<slug>.invalid/`, a name that never resolves (RFC 2606), and
  it is active, so GitHub records each delivery it fails to make in the
  App's log. The manifest sets it, and `Paste`; GitHub's
  `Reconcile { forge }` repairs that address alone when it differs.
- **No secret.** A GitHub forge has no `WebhookSecret` record: the
  conversion's webhook secret is never kept, `Paste` draws none, and
  the routing hands the access `webhook_secret: None`. The forge has no
  path on the webhooks' listener, and the log's reads are vouched for by
  TLS and the App's JWT.

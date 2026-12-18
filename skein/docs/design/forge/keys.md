Contract: the key marker skein's forge kit writes at the head of what it creates on a forge, and the effect key inside it; every later version of a service's client reads them back from the forge to find its own writes, so a change strands the keys already written.

# The forge kit: keys and their markers

What the kit writes inside what it creates: keys' markers, and nothing else of
its own; every other byte a write carries is the owner's. The code is
`skein_forge::marker` and `skein_forge_client::effect_key`; their tests pin
these bytes.

## 1. The effect key

`effect_key(namespace, identity, max)` gives:

- the version, one byte, `1`;
- the namespace's length, two bytes big-endian;
- the namespace;
- the identity.

It is none for an empty namespace or one over 65535 bytes, an empty identity,
or a total over `max`. The key's first byte is its version; the marker has none
of its own.

- **The namespace** is the owner's, stable across restarts and releases; two
  services on one forge have two, and owners that share a repository tell their
  creations apart by it.
- **The identity** is the owner's nonempty bytes: the same effect has the same,
  different effects different ones. The kit never inspects it.

## 2. The marker

- **Where:** at the head of an issue's body, a comment or a review. A pull
  request has no marker: its key is its branches.
- **Its bytes:** `<!-- `, the word, `:key `, the key in lowercase hexadecimal,
  then ` -->` and a line feed, then the text. It is an HTML comment, which the
  forges' rendering hides. Its length is twice the key's length plus the
  word's length plus 15 bytes; the body sent is the marker and the text.
- **The word is the owner's:** 1 to 16 bytes of lowercase ASCII letters, digits
  and `-`, checked at the component's start. Services that share a forge each
  have their own word and their own namespace.
- **Decoded** only from a body whose first bytes are `<!-- `, the word and
  `:key `, then an even count of lowercase hexadecimal digits, then ` -->` and
  a line feed. Any other body has no key: another word's marker, an odd count
  of digits, an upper-case digit, a missing line feed, or a body the dialect
  did not keep whole.
- **One code serves every use:** the writes' encoders, and the decoders of
  items, comments, reviews and deliveries.

## 3. Belief

The marker code only encodes and decodes, and never judges a key. A key read
from the forge is the owner's when all of these hold:

- its version is `1`;
- its namespace is the client's configured namespace, with a nonempty identity
  after it;
- its author is the configured writer of that forge.

Until a forge has a writer, the client believes no key of it. A person who
copies a marker into their own comment gives it no provenance. A comment or a
review settles a lost write's search only if it is original (not revised, its
provenance known) and carries the write's key, believed; an issue, whose
summary carries no provenance, by its key, believed, alone.

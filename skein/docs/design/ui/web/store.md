Contract: how the small store and the kept store hold an application's records in the browser's storage; a page of a later bundle reads what an earlier one wrote.

# The stores' records

`skein-ui-web`'s `store` keeps an application's records, each a key and a value of bytes,
under the application's prefix. What the bytes mean is the application's.

- **The small store** is the tab's session storage: it survives a reload and goes with the
  tab. **The kept store** is the browser's local storage, read by every tab of the origin at
  its start; no tab is told of another's write. Both hold records in one form.
- **A record** is one storage item: its key, the application's prefix followed by the record's
  key in base64; its value, the record's value in base64; base64 in the standard alphabet with
  padding.
- **Read whole at start:** every item whose key starts with the prefix, its key's rest and its
  value decoded; an item that doesn't decode is skipped.
- **A write fails** when the platform refuses it, its quota full, or when the bytes of the keys
  and values held under the prefix, the written record's in place of any it replaces, would
  pass the store's own bound, the application's parameter, unbounded where it gives none. A
  page without the storage (a private window that refuses it) reads no record and refuses
  every write. The worker's platform keeps the small store's items in the page's memory, in
  the same form, so a reload starts with none, and has no kept store.
- **What a store holds:** the small store, what the application keeps across a reload, its
  requests among them; the kept store, what a person chooses once for every tab, never a
  request, a credential or a stream's place.

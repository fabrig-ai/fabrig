# Documents results

`documents show` returns `commit`, `kept`, and `files`, in name order.
Each file gives `name`, `link`, `bytes`, and `encoding`. `kept` is true
when the result came from the retained copy rather than the forge.

`documents versions` returns `commits` and `more`. Each commit gives
`commit`, `time` (Unix seconds), and `subject`. Pages start at 1 and hold
up to 50 commits, newest first.

`documents change` returns `from`, `to`, and `files`, in name order.
Each file gives `name`, `edit` (`added`, `removed` or `changed`), `diff`
and `encoding`. An empty `files` array means no change.

`bytes` and `diff` are strings, with `encoding` set to `utf-8` for valid
text or `base64` for other bytes. Printed commit hashes use the forge's
full width.

`task show` adds `documents`, either null or a record of `ref`, `head`
and `saved`. A missing head or save is null. A save has `outcome` and
`at` (Unix nanoseconds). A standing offer's `documents` is its commit or
null.

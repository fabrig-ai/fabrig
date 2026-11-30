#!/bin/sh
# Compare a request with what landed (temper/docs/design/client/journey-writer-requests.md, 1.1).
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd) || exit 1
cd -- "$root" || exit 1
exec cargo run --locked --quiet -p temper-client-journeys -- look-compare "$@"

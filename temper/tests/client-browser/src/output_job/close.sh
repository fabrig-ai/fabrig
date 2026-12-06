#!/bin/sh
# .temper/hooks/close: the worker passes close and the request path; this
# fixture settles no files. See temper/docs/design/protocol/tooling.md, 4.2.
set -eu
[ "$1" = close ] && [ -f "$2" ] || exit 1

# The reader releases each group. All releases share the 20 s wait budget.
waited=0
wait_for_reader() {
    while [ ! -f '@release@-'"$1" ]; do
        [ "$waited" -lt 100 ] || exit 1
        /bin/sleep 0.2
        waited=$((waited + 1))
    done
}

i=1
padding='The goal is settling its branch. This line is long enough to wrap in the browser so that twenty numbered lines need scrolling. '
while [ "$i" -le 20 ]; do
    case "$i" in
        1|6|10|16|18) wait_for_reader "$i" ;;
    esac
    /bin/sleep 0.2
    if [ "$((i % 3))" -eq 0 ]; then
        printf 'Hook line %02d: %s%s\n' "$i" "$padding" "$padding" >&2
    else
        printf 'Hook line %02d: %s%s\n' "$i" "$padding" "$padding"
    fi
    i=$((i + 1))
done
printf '{"settled":[]}\n' > "$TEMPER_JOB/result.json"
exit 0

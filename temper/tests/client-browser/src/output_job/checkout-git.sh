#!/bin/sh
# Fake git keeps path and bytes but no executable mode. Restore the mode of
# the one fixture hook after checkout; all git work stays with the fake.
set -eu
case " $* " in
    *' checkout --force --detach '*|*' clean -ffdxq '*) ;;
    *) exec "${0%/*}/fake/git" "$@" ;;
esac
"${0%/*}/fake/git" "$@"
for arg in "$@"; do
    case "$arg" in
        --work-tree=*)
            hook=${arg#--work-tree=}/.temper/hooks/close
            if [ -f "$hook" ]; then /bin/chmod +x "$hook"; fi
            break
            ;;
    esac
done

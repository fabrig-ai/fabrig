#!/bin/sh
# Fake git keeps path and bytes but no executable mode. Restore the mode of
# the one fixture hook after checkout; all git work stays with the fake.
set -eu

# Fake git checks the worker's exact environment. Strip what sh adds.
case " $* " in
    *' checkout --force --detach '*|*' clean -ffdxq '*) ;;
    *) exec /usr/bin/env -u PWD -u SHLVL -u _ "${0%/*}/fake/git" "$@" ;;
esac
/usr/bin/env -u PWD -u SHLVL -u _ "${0%/*}/fake/git" "$@"
for arg in "$@"; do
    case "$arg" in
        --work-tree=*)
            hook=${arg#--work-tree=}/.temper/hooks/close
            if [ -f "$hook" ]; then /bin/chmod +x "$hook"; fi
            break
            ;;
    esac
done

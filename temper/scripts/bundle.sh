#!/bin/sh
# Build the browser bundle (client/web/testing.md, 3; temper/docs/design/playground.md, 7).
set -eu
profile=debug
flag=
playground=false
reuse=false
mount=
while [ "$#" -gt 0 ]; do
    case "$1" in
    --release) profile=web; flag="--profile web" ;;
    --playground) playground=true ;;
        --reuse) reuse=true ;;
    --hosted-playground)
        [ "$#" -ge 2 ] || { echo "scripts/bundle.sh: missing playground mount" >&2; exit 2; }
        case "$2" in
            /*/) echo "scripts/bundle.sh: use a mount without a trailing slash" >&2; exit 2 ;;
            /?*) mount=$2 ;;
            *) echo "scripts/bundle.sh: use an absolute playground mount" >&2; exit 2 ;;
        esac
        playground=true
        shift
        ;;
    *) break ;;
    esac
    shift
done
if [ "$#" -ne 1 ]; then
    echo "usage: scripts/bundle.sh [--release | --playground [--reuse] | --hosted-playground MOUNT] OUT" >&2
    exit 2
fi
if [ "$playground" = true ] && [ -n "$flag" ]; then
    echo "scripts/bundle.sh: --playground cannot be combined with other options" >&2
    exit 2
fi
if [ "$reuse" = true ] && { [ "$playground" = false ] || [ -n "$mount" ]; }; then
    echo "scripts/bundle.sh: --reuse requires --playground" >&2
    exit 2
fi
out=$1
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-../target}
if [ -e "$out" ] && [ ! -e "$out/index.html" ]; then
    echo "scripts/bundle.sh: $out exists and holds no index.html" >&2
    exit 1
fi
shell=crates/temper-client-shell-web
if [ "$playground" = false ]; then
    cargo build --target wasm32-unknown-unknown $flag -p temper-client-web-page
    cargo build -p skein-ui-bundle
    "$target/debug/skein-ui-bundle" \
        --module "$target/wasm32-unknown-unknown/$profile/temper_client_web_page.wasm" \
        --name temper_client_web_page --prefix /bundle/ \
        --page "$shell/page.html" --placeholder "$shell/loading.html" \
        --placeholder-stylesheet "$shell/loading.css" \
        --stylesheet "$shell/temper.css" \
        --stylesheet "$shell/task-pages.css" \
        --files "$shell/files" \
        --noscript 'temper needs WebAssembly and scripts.' \
        --out "$out" >&2
else
    page=crates/temper-playground-page
    headers=crates/temper-engine-service-component/src/clients/playground-headers
    TEMPER_INTERNAL_PLAYGROUND_BASE_PATH="$mount" cargo build --target wasm32-unknown-unknown --profile web -p temper-playground-page
    cargo build --target wasm32-unknown-unknown --profile playground -p temper-playground
    cargo build -p skein-ui-bundle
    set -- --gzip off --page "$page/playground/index.html"
    if [ -n "$mount" ]; then
        set -- --page "$page/playground/hosted.html" \
            --placeholder "$shell/loading.html" --placeholder-stylesheet "$shell/loading.css" \
            --noscript 'Temper’s playground needs JavaScript and WebAssembly.'
    fi
    prefix="$mount/bundle/"
    set -- "$target/debug/skein-ui-bundle" "$@" \
        --module "$target/wasm32-unknown-unknown/web/temper_playground_page.wasm" \
        --name temper_playground_page --prefix "$prefix" \
        --worker "temper_playground=$target/wasm32-unknown-unknown/playground/temper_playground.wasm" \
        --stylesheet "$shell/temper.css" \
        --stylesheet "$shell/task-pages.css" \
        --stylesheet "$page/playground/playground.css" \
        --files "$shell/files"
    if [ "$reuse" = true ]; then
        directory=$(python3 -I -B scripts/reuse-playground-bundle.py "$out" "$headers" "$@")
    else
        directory=$("$@" --out "$out")
        sed "s|{bundle}|$prefix${directory##*/}|g" "$headers" > "$out/headers"
    fi
    echo "$directory" >&2
fi
echo "$(cd "$out" && pwd)"

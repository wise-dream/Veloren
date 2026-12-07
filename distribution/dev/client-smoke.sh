#!/usr/bin/env bash
# Starts a client build the way a player would (unzip, run) in a throwaway container with a virtual
# screen and software rendering, and checks that it gets to the main menu and, optionally, that it
# connects to a game server without a version mismatch. No Rust, no GPU, no account needed.
#
#   client-smoke.sh [--wine] [--connect HOST:PORT] ZIP OUTDIR
#
#   --wine           the zip is a Windows build: run the .exe under Wine (Vulkan via lavapipe;
#                    Wine's own D3D12 shader compiler cannot build Veloren's shaders, real
#                    Windows can)
#   --connect ADDR   after the menu: set ADDR as the server, press "Multiplayer" and check the
#                    handshake: the version check passes and the login dialog of the server's auth
#                    server appears (no password is entered)
#
# OUTDIR gets menu.png, connect.png, client.log and result.txt; exit code 0 = all checks passed.
# Images: distribution/dev/clienttest (Ubuntu 22.04 desktop libs) and distribution/dev/wintest.
set -euo pipefail

WINE=0 CONNECT=""
while [[ ${1:-} == --* ]]; do
    case $1 in
        --wine) WINE=1; shift ;;
        --connect) CONNECT=$2; shift 2 ;;
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
done
ZIP=$(realpath "${1:?zip}") OUT=${2:?outdir}
HERE=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$OUT" && OUT=$(realpath "$OUT") && chmod 777 "$OUT"
rm -f "$OUT"/*.png "$OUT"/client.log "$OUT"/result.txt

if (( WINE )); then IMAGE=wd-wintest; CTX=$HERE/wintest; else IMAGE=wd-clienttest; CTX=$HERE/clienttest; fi
docker image inspect "$IMAGE" >/dev/null 2>&1 || docker build -q -t "$IMAGE" "$CTX" >/dev/null

cat >"$OUT/.run.sh" <<'EOS'
#!/bin/bash
set -u
cd ~ && unzip -q /in/game.zip -d game && cd game
Xvfb :1 -screen 0 1280x720x24 -nolisten tcp >/dev/null 2>&1 &
export DISPLAY=:1 RUST_LOG=info,veloren_client=debug
sleep 2
if [[ -f veloren-voxygen.exe ]]; then
    run() { WGPU_BACKEND=vulkan WINEDEBUG=-all wine ./veloren-voxygen.exe >>/out/client.log 2>&1; }
else
    run() { ./veloren-voxygen >>/out/client.log 2>&1; }
fi
wait_menu() { # the menu is up once the renderer has compiled its pipelines and idles
    for _ in $(seq 1 30); do sleep 5; grep -q 'Using Rgba16Float as the intermediate format' /out/client.log && break; done
    sleep 25
}
run & wait_menu
import -window root /out/menu.png
if [[ -n ${CONNECT:-} ]]; then
    # Point the client at the server under test: settings exist after the first start.
    pkill -f veloren-voxygen; sleep 3
    sed -i "s|default_server: \"[^\"]*\"|default_server: \"$CONNECT\"|" userdata/voxygen/settings.ron
    grep -o 'default_server: "[^"]*"' userdata/voxygen/settings.ron >>/out/client.log
    run & wait_menu
    xdotool mousemove 639 321 click 1          # "Multiplayer"
    sleep 25
    import -window root /out/connect.png
fi
pkill -f veloren-voxygen; sleep 2
EOS
chmod +x "$OUT/.run.sh"

timeout 420 docker run --rm --cpus 4 --memory 6g -e CONNECT="$CONNECT" \
    -v "$ZIP:/in/game.zip:ro" -v "$OUT/.run.sh:/in/run.sh:ro" -v "$OUT:/out" "$IMAGE" /in/run.sh >/dev/null 2>&1 || true
rm -f "$OUT/.run.sh"
sed -i 's/\x1b\[[0-9;]*m//g' "$OUT/client.log" 2>/dev/null || true

ok=1
check() { # description, command...
    local d=$1; shift
    if "$@"; then echo "ok    $d"; else echo "FAIL  $d"; ok=0; fi
}
{
    echo "build: $(unzip -p "$ZIP" BUILD_INFO.json | python3 -I -c 'import json,sys; b=json.load(sys.stdin); print(b["version"], b["platform"], b["commit"][:12])')"
    check "renderer started ($(grep -o 'selected graphics device info.name="[^"]*" info.vendor=[0-9]* info.backend=[A-Za-z0-9]*' "$OUT/client.log" | head -1 | sed 's/info\.//g'))" \
        grep -q 'selected graphics device' "$OUT/client.log"
    check "no panic" bash -c "! grep -q 'VOXYGEN HAS PANICKED' '$OUT/client.log'"
    check "main menu screenshot taken" test -s "$OUT/menu.png"
    if [[ -n $CONNECT ]]; then
        check "connected to $CONNECT" grep -q 'Connecting Tcp to' "$OUT/client.log"
        if grep -q 'versions might be incompatible' "$OUT/client.log"; then
            echo "FAIL  version check: $(grep -o 'Server is running.*incompatible' "$OUT/client.log" | head -1)"; ok=0
        else
            echo "ok    version check: client and server report the same commit"
        fi
        check "server handed over to its auth server (login dialog)" grep -q 'Auth Server: Some' "$OUT/client.log"
    fi
    (( ok )) && echo "RESULT: PASS" || echo "RESULT: FAIL"
} | tee "$OUT/result.txt"
(( ok ))

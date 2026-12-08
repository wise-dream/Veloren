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
#   --connect ADDR   after the menu: set ADDR as the server and check the handshake: the version
#                    check passes and the server hands the client over to its login server.
#                    0.1.1+ (login screen with name and password): the name `smoke_test` and the
#                    password from $SMOKE_PASSWORD are entered and Enter pressed; on a login
#                    server with accounts (the test world) that account must exist:
#                    `veloren-test auth passwd smoke_test` with the same password. Without
#                    SMOKE_PASSWORD a dummy password is sent: the login server answers "wrong
#                    password", which costs one failed attempt there, so point --connect at the
#                    test world, not the main one. With the right password the check goes on to
#                    the character selection. Pass the password in the environment, never as an
#                    argument: SMOKE_PASSWORD=$(cat file) client-smoke.sh --connect ...
#                    0.1.0 (old menu): "Multiplayer" is pressed and the login dialog of the login
#                    server must appear; no password is entered.
#
# OUTDIR gets menu.png, connect.png (+ charselect.png), client.log and result.txt; exit code 0 =
# all checks passed.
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
    if grep -q '^login-problem-retry' assets/voxygen/i18n/en/login.ftl 2>/dev/null; then
        # 0.1.1+: name and password on the login screen; repeat start = focus in the password
        sed -i 's|username: "[^"]*"|username: "smoke_test"|' userdata/voxygen/settings.ron
        echo "login screen: 0.1.1+" >>/out/client.log
        run & wait_menu
        # from stdin: the password never shows up in a process list
        printf %s "${SMOKE_PASSWORD:-smoke-test-not-a-password}" | xdotool type --delay 40 --file -
        xdotool key Return
        sleep 25
        import -window root /out/connect.png
        if [[ -n ${SMOKE_PASSWORD:-} ]]; then
            for _ in $(seq 1 24); do grep -q 'Initial sync done' /out/client.log && break; sleep 5; done
            sleep 15
            import -window root /out/charselect.png
        fi
    else
        run & wait_menu
        xdotool mousemove 639 321 click 1          # "Multiplayer"
        sleep 25
        import -window root /out/connect.png
    fi
fi
pkill -f veloren-voxygen; sleep 2
EOS
chmod +x "$OUT/.run.sh"

timeout 600 docker run --rm --cpus 4 --memory 6g -e CONNECT="$CONNECT" -e SMOKE_PASSWORD \
    -v "$ZIP:/in/game.zip:ro" -v "$OUT/.run.sh:/in/run.sh:ro" -v "$OUT:/out" "$IMAGE" /in/run.sh >/dev/null 2>&1 || true
rm -f "$OUT/.run.sh"
sed -i 's/\x1b\[[0-9;]*m//g' "$OUT/client.log" 2>/dev/null || true

ok=1
shown() { # a screenshot with something on it: a black screen is a few hundred bytes of PNG
    [[ -f $1 ]] && (( $(stat -c %s "$1") > 20000 ))
}
check() { # description, command...
    local d=$1; shift
    if "$@"; then echo "ok    $d"; else echo "FAIL  $d"; ok=0; fi
}
{
    echo "build: $(unzip -p "$ZIP" BUILD_INFO.json | python3 -I -c 'import json,sys; b=json.load(sys.stdin); print(b["version"], b["platform"], b["commit"][:12])')"
    check "renderer started ($(grep -o 'selected graphics device info.name="[^"]*" info.vendor=[0-9]* info.backend=[A-Za-z0-9]*' "$OUT/client.log" | head -1 | sed 's/info\.//g'))" \
        grep -q 'selected graphics device' "$OUT/client.log"
    # "panicked at" also catches a panic inside the panic hook, which never prints the banner
    check "no panic" bash -c "! grep -qE 'VOXYGEN HAS PANICKED|panicked at' '$OUT/client.log'"
    check "main menu on screen" shown "$OUT/menu.png"
    if [[ -n $CONNECT ]]; then
        check "connected to $CONNECT" grep -q 'Connecting Tcp to' "$OUT/client.log"
        if ! grep -q 'Connecting Tcp to' "$OUT/client.log"; then
            echo "FAIL  version check: no connection, nothing to compare"; ok=0
        elif grep -q 'versions might be incompatible' "$OUT/client.log"; then
            echo "FAIL  version check: $(grep -o 'Server is running.*incompatible' "$OUT/client.log" | head -1)"; ok=0
        else
            echo "ok    version check: client and server report the same commit"
        fi
        check "server handed over to its auth server" grep -q 'Auth Server: Some' "$OUT/client.log"
        if [[ -n ${SMOKE_PASSWORD:-} ]]; then
            check "login accepted, character selection loaded" grep -q 'Initial sync done' "$OUT/client.log"
            check "character selection on screen" shown "$OUT/charselect.png"
        fi
    fi
    (( ok )) && echo "RESULT: PASS" || echo "RESULT: FAIL"
} | tee "$OUT/result.txt"
# `ok` changed in the pipeline's subshell, not here: the verdict is the last line
grep -qx 'RESULT: PASS' "$OUT/result.txt"

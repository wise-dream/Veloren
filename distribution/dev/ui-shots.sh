#!/usr/bin/env bash
# Screenshots of the real game client at a given screen size, window mode, UI scale and language,
# driven by a small scenario (keyboard, mouse, waits). Runs in a throwaway container with a virtual
# screen and software rendering (lavapipe), like client-smoke.sh; nothing is installed on the host.
# Use it for every visual change of the game UI (docs/design/SCREEN_STANDARDS.md, "Visual check").
#
#   ui-shots.sh [options] GAME OUTDIR SCENARIO
#
#   GAME      a client zip (as players get it), a directory with veloren-voxygen + assets/, or
#             "worktree": target/$PROFILE/veloren-voxygen with the working tree's assets/
#             (fastest loop: build-client.sh or cargo build, then shoot; no packaging)
#   OUTDIR    gets <tag>-<name>.png for every `shot`, <tag>-client.log
#   SCENARIO  bash file run inside the container after the client is configured; helpers:
#               launch                start the game, return once the main menu is drawn
#               shot NAME             screenshot of the whole screen
#               key KEY...            xdotool key names: Tab, Return, Escape, ctrl+a, ...
#               typ TEXT              type text
#               click FX FY           click at a fraction of the screen (0.5 0.5 = centre)
#               pause SECONDS
#               quit_game             close the game window like a player (WM close)
#               relaunch              quit_game + launch (keeps settings: "second start")
#               wait_log REGEX [S]    wait until the client log matches (default 60 s)
#             Variables: W H (screen), TAG, MODE, SCALE, LANG_ID
#
# Options:
#   --res WxH        screen size (default 1920x1080)
#   --window WxH     windowed mode with this window size (default: borderless fullscreen)
#   --scale S        auto (game default: relative to 1920x1080) or a fixed factor such as 1.25
#   --lang ID        en, ru, ... (default en)
#   --tag NAME       screenshot name prefix (default <res>-<fs|win>-<scale>-<lang>)
#   --settings RON   extra top-level fields for settings.ron, e.g. 'networking: (username: "x")'
#   --env K=V        extra environment for the game (repeatable)
#   --wine           GAME is a Windows build: run the .exe under Wine (Vulkan via lavapipe)
#   PROFILE=no_overflow (for GAME=worktree), READY=25 (seconds after the renderer is up)
set -euo pipefail

RES=1920x1080 WIN="" SCALE=auto LANG_ID=en TAG="" EXTRA_SETTINGS="" WINE=0 ENVS=()
while [[ ${1:-} == --* ]]; do
    case $1 in
        --res) RES=$2; shift 2 ;;
        --window) WIN=$2; shift 2 ;;
        --scale) SCALE=$2; shift 2 ;;
        --lang) LANG_ID=$2; shift 2 ;;
        --tag) TAG=$2; shift 2 ;;
        --settings) EXTRA_SETTINGS=$2; shift 2 ;;
        --env) ENVS+=(-e "$2"); shift 2 ;;
        --wine) WINE=1; shift ;;
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
done
GAME=${1:?GAME} OUT=${2:?OUTDIR} SCEN=$(realpath "${3:?SCENARIO}")
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(git -C "$HERE" rev-parse --show-toplevel)
W=${RES%x*} H=${RES#*x}
MODE=$([[ -n $WIN ]] && echo win || echo fs)
TAG=${TAG:-$RES-$MODE-$SCALE-$LANG_ID}
mkdir -p "$OUT" && OUT=$(realpath "$OUT") && chmod 777 "$OUT"

mounts=()
if [[ $GAME == worktree ]]; then
    bin=${CARGO_TARGET_DIR:-$ROOT/target}/${PROFILE:-no_overflow}/veloren-voxygen
    [[ -x $bin ]] || { echo "no $bin: build first" >&2; exit 1; }
    mounts+=(-v "$bin:/in/bin/veloren-voxygen:ro" -v "$ROOT/assets:/in/bin/assets:ro")
elif [[ -d $GAME ]]; then
    mounts+=(-v "$(realpath "$GAME"):/in/bin:ro")
else
    mounts+=(-v "$(realpath "$GAME"):/in/game.zip:ro")
fi

if (( WINE )); then IMAGE=wd-wintest; CTX=$HERE/wintest; else IMAGE=wd-clienttest; CTX=$HERE/clienttest; fi
# Rebuild the image when its Dockerfile changed (label = Dockerfile hash).
sum=$(sha256sum "$CTX/Dockerfile" | cut -c1-16)
if [[ $(docker image inspect -f '{{index .Config.Labels "wd.dockerfile"}}' "$IMAGE" 2>/dev/null) != "$sum" ]]; then
    docker build -q --label "wd.dockerfile=$sum" -t "$IMAGE" "$CTX" >/dev/null
fi

if [[ $SCALE == auto ]]; then ui_scale='RelativeToWindow((1920.0, 1080.0))'; else ui_scale="Absolute($SCALE)"; fi
if [[ -n $WIN ]]; then
    fs=false wsize="(${WIN%x*}, ${WIN#*x})"
else
    fs=true wsize="($W, $H)"
fi
settings="(
    graphics: (
        window: (size: $wsize, maximised: false),
        fullscreen: (enabled: $fs, mode: Borderless, resolution: ($W, $H), bit_depth: None, refresh_rate_millihertz: None),
    ),
    interface: (ui_scale: $ui_scale),
    language: (selected_language: \"$LANG_ID\"),
    ${EXTRA_SETTINGS:+$EXTRA_SETTINGS,}
)"

run=$(mktemp -d)
printf '%s\n' "$settings" >"$run/settings.ron"
cp "$SCEN" "$run/scenario.sh"
cat >"$run/run.sh" <<'EOS'
#!/bin/bash
set -u
cd ~
if [[ -f /in/game.zip ]]; then unzip -q /in/game.zip -d game; else mkdir game && cp -r /in/bin/. game/; fi
cd game
export VELOREN_USERDATA=$HOME/game/userdata
mkdir -p userdata/voxygen && cp /in/run/settings.ron userdata/voxygen/settings.ron
Xvfb :1 -screen 0 "${W}x${H}x24" -nolisten tcp >/dev/null 2>&1 &
export DISPLAY=:1
sleep 1
openbox >/dev/null 2>&1 &
sleep 1
LOG=/out/$TAG-client.log
: >"$LOG"
export RUST_LOG=${RUST_LOG:-info,veloren_client=debug}
if [[ -f veloren-voxygen.exe ]]; then
    game() { WGPU_BACKEND=vulkan WINEDEBUG=-all wine ./veloren-voxygen.exe >>"$LOG" 2>&1; }
else
    game() { ./veloren-voxygen >>"$LOG" 2>&1; }
fi
wait_log() { # REGEX [seconds]
    local t=${2:-60}
    for _ in $(seq 1 "$t"); do grep -qE "$1" "$LOG" && return 0; sleep 1; done
    echo "timeout waiting for /$1/" >>"$LOG"; return 1
}
launch() {
    local before; before=$(grep -c 'Using Rgba16Float as the intermediate format' "$LOG")
    game &
    for _ in $(seq 1 150); do
        (( $(grep -c 'Using Rgba16Float as the intermediate format' "$LOG") > before )) && break
        sleep 1
    done
    sleep "${READY:-25}"
}
shot() { import -window root "/out/$TAG-$1.png"; echo "shot $1" >>"$LOG"; }
key() { xdotool key --delay 120 "$@"; sleep 0.6; }
typ() { xdotool type --delay 60 "$1"; sleep 0.4; }
click() { xdotool mousemove "$(awk -v f="$1" -v w="$W" 'BEGIN{printf "%d", f*w}')" "$(awk -v f="$2" -v h="$H" 'BEGIN{printf "%d", f*h}')" click 1; sleep 0.8; }
pause() { sleep "$1"; }
quit_game() {
    local wid; wid=$(xdotool search --onlyvisible --class veloren 2>/dev/null | head -1)
    # like a player: the window manager asks the game to close (Alt+F4), no forced destroy
    [[ -n $wid ]] && { xdotool windowactivate --sync "$wid" 2>/dev/null; xdotool key --clearmodifiers alt+F4; }
    for _ in $(seq 1 20); do pgrep -f veloren-voxygen >/dev/null || return 0; sleep 1; done
    pkill -f veloren-voxygen; sleep 2
}
relaunch() { quit_game; launch; }
source /in/run/scenario.sh
quit_game
cp userdata/voxygen/settings.ron "/out/$TAG-settings-after.ron" 2>/dev/null
true
EOS
chmod 755 "$run" "$run/run.sh" && chmod 644 "$run/settings.ron" "$run/scenario.sh"

timeout "${TIMEOUT:-900}" docker run --rm --cpus "${CPUS:-4}" --memory 6g \
    -e W="$W" -e H="$H" -e TAG="$TAG" -e MODE="$MODE" -e SCALE="$SCALE" -e LANG_ID="$LANG_ID" \
    -e READY="${READY:-25}" "${ENVS[@]}" \
    "${mounts[@]}" -v "$run:/in/run:ro" -v "$OUT:/out" "$IMAGE" /in/run/run.sh >/dev/null 2>&1 || true
rm -rf "$run"
sed -i 's/\x1b\[[0-9;]*m//g' "$OUT/$TAG-client.log" 2>/dev/null || true
if grep -q 'VOXYGEN HAS PANICKED' "$OUT/$TAG-client.log" 2>/dev/null; then
    echo "$TAG: PANIC (see $OUT/$TAG-client.log)" >&2; exit 1
fi
ls "$OUT" | grep -c "^$TAG-.*\.png$" | xargs -I{} echo "$TAG: {} screenshots"

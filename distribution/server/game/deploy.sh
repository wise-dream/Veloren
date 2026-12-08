#!/usr/bin/env bash
# Veloren server CD: build veloren-server-cli for the target commit, package it into a Docker image
# (the repo's server-cli/Dockerfile) and swap the running server, with a verified backup and an
# automatic rollback. Installed by distribution/server/install.sh as /opt/veloren/scripts/deploy.sh.
#
# Target commit (TRACK):
#   release: the commit of the newest stable client release, written by vdist to
#            /opt/veloren/dist/state/server_target. Client and server are then always built from the
#            same commit (the client compares git hash + timestamp with the server).
#   target:  any commit written to $TARGET_FILE (the test server: `veloren-test deploy <ref>`).
#            If $STATE/follow_branch names a branch, its head is written to $TARGET_FILE first.
#   branch:  the head of $BRANCH (the behaviour before 2026-12-07: every push redeploys).
# If an image for the target commit already exists (veloren-server:<sha12>), it is reused: rolling
# back to one of the last KEEP_IMAGES versions takes a restart, not a rebuild.
#
# A deploy:  stop the server (graceful, countdown for players) -> back up userdata (world state,
# characters DB, configs) and verify the archive -> start the new image -> wait for the healthcheck
# -> check over the real game protocol that it runs exactly the target commit. Any failure after the
# stop restores userdata from that backup and starts the previous image again (and checks it).
#
#   deploy.sh watch      poll forever (veloren-cd.service, veloren-test-cd.service)
#   deploy.sh            deploy once if the target moved
#   deploy.sh --force    redeploy the target even if already deployed / failed
#
# Another instance (the test server) uses the same script with DEPLOY_ENV=<file> setting ROOT,
# CONTAINER, IMAGE_REPO, ... (see /opt/veloren-test/deploy.env).
set -Eeuo pipefail

[[ -n ${DEPLOY_ENV:-} ]] && source "$DEPLOY_ENV"
ROOT=${ROOT:-/opt/veloren}
GH_REPO=${GH_REPO:-wise-dream/veloren}
REPO_URL=https://github.com/$GH_REPO.git
BRANCH=${BRANCH:-master}
TRACK=${TRACK:-release}                         # release | target | branch (see above)
TARGET_FILE=${TARGET_FILE:-/opt/veloren/dist/state/server_target}
POLL_SECS=${POLL_SECS:-30}
JOBS=${JOBS:-10}
HEALTH_TIMEOUT=${HEALTH_TIMEOUT:-900}           # env override is also used to test the rollback
KEEP_IMAGES=${KEEP_IMAGES:-3}
KEEP_BACKUPS=${KEEP_BACKUPS:-5}
KEEP_LOGS=${KEEP_LOGS:-30}
IMAGE_REPO=${IMAGE_REPO:-veloren-server}
REUSE_REPOS=${REUSE_REPOS-veloren-server-test}  # images of the same commit built by another instance
SERVER_PROFILE=${SERVER_PROFILE:-release}       # cargo profile; images are reused only within one
CONTAINER=${CONTAINER:-veloren-server}
GAME_PORT=${GAME_PORT:-14004}                   # host port, for the protocol check
STATUS_CONTEXT=${STATUS_CONTEXT:-deploy/server}
POST_DEPLOY=${POST_DEPLOY-systemctl start --no-block vdist-sync.service}   # tell the site at once
PROBE=${PROBE:-/opt/veloren/scripts/probe.py}

SRC=${SRC:-$ROOT/src}
CTX=$ROOT/build/context
STATE=$ROOT/state
LOGS=$ROOT/logs
BACKUPS=$ROOT/backups

export HOME=/root
export PATH=/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
# Shared by all instances: dependencies are compiled once.
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/opt/veloren/build/target}

log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*"; }

if [[ ${1:-} == watch ]]; then
    log "watching (track: $TRACK) every ${POLL_SECS}s"
    while :; do
        "$0" || true
        sleep "$POLL_SECS"
    done
fi

FORCE=0
[[ ${1:-} == --force ]] && FORCE=1

mkdir -p "$STATE" "$LOGS" "$BACKUPS"
exec 9>"$STATE/deploy.lock"
flock -n 9 || { log "another deploy is running"; exit 0; }

read_target() { { tr -dc '0-9a-f' <"$TARGET_FILE"; } 2>/dev/null || true; }
case $TRACK in
    release|target)
        if [[ $TRACK == target && -s $STATE/follow_branch ]]; then
            fb=$(tr -d '[:space:]' <"$STATE/follow_branch")
            head=$(git ls-remote "$REPO_URL" "refs/heads/$fb" | cut -f1) || head=""
            if [[ -n $head && $head != "$(read_target)" ]]; then
                echo "$head" >"$TARGET_FILE.new" && mv "$TARGET_FILE.new" "$TARGET_FILE"
            fi
        fi
        SHA=$(read_target)
        [[ -n $SHA ]] || exit 0                      # nothing to deploy yet
        [[ ${#SHA} == 40 ]] || { log "bad commit in $TARGET_FILE"; exit 1; }
        ;;
    branch)
        SHA=$(git ls-remote "$REPO_URL" "refs/heads/$BRANCH" | cut -f1)
        [[ -n $SHA ]] || { log "cannot read $BRANCH from $REPO_URL"; exit 1; }
        ;;
    *) log "unknown TRACK=$TRACK"; exit 1 ;;
esac
deployed=$(cat "$STATE/deployed_sha" 2>/dev/null || true)
failed=$(cat "$STATE/failed_sha" 2>/dev/null || true)
if (( ! FORCE )) && [[ $SHA == "$deployed" || $SHA == "$failed" ]]; then
    exit 0
fi

SHORT=${SHA:0:12}
LOG=$LOGS/$(date -u +%Y%m%dT%H%M%SZ)-$SHORT.log
exec > >(tee -a "$LOG") 2>&1

gh_status() { # state description
    [[ -n $STATUS_CONTEXT ]] || return 0
    gh api -X POST "repos/$GH_REPO/statuses/$SHA" -f state="$1" -f context="$STATUS_CONTEXT" \
        -f description="${2:0:140}" >/dev/null 2>&1 || log "warn: could not post GitHub status"
}
post_deploy() { [[ -z $POST_DEPLOY ]] || $POST_DEPLOY || log "warn: post-deploy hook failed"; }
fail() {
    trap - ERR
    log "FAILED: $1"
    echo "$SHA" >"$STATE/failed_sha"
    gh_status failure "$1"
    post_deploy
    exit 1
}
dc() { docker compose --project-directory "$ROOT" -f "$ROOT/compose.yaml" "$@"; }

SWAP=0          # 1 once the old server was stopped: any error from then on means "roll back"
BACKUP=""
PREV_IMAGE=$(cat "$STATE/deployed_image" 2>/dev/null || true)   # last image that passed all checks
on_error() {
    local line=$1
    if (( SWAP )); then
        rollback "deploy.sh error at line $line"
    fi
    fail "deploy.sh error at line $line (see $LOG)"
}
trap 'on_error $LINENO' ERR

wait_healthy() {
    local deadline=$((SECONDS + HEALTH_TIMEOUT)) st
    while (( SECONDS < deadline )); do
        st=$(docker inspect -f '{{.State.Status}}/{{.RestartCount}}/{{if .State.Health}}{{.State.Health.Status}}{{end}}' \
            "$CONTAINER" 2>/dev/null || echo missing)
        case $st in
            running/0/healthy) return 0 ;;
            running/0/*) sleep 5 ;;
            *) log "container state: $st"; return 1 ;;
        esac
    done
    log "timed out after ${HEALTH_TIMEOUT}s"
    return 1
}

# The healthcheck only proves the port is open. This speaks the game protocol and compares the
# git hash the server reports with the commit we meant to run (what a client compares, too).
version_ok() { # sha
    local i
    for i in 1 2 3 4 5 6; do
        if python3 "$PROBE" 127.0.0.1 "$GAME_PORT" --expect-hash "${1:0:8}" --timeout 10 >/dev/null 2>"$STATE/probe.err"; then
            log "game protocol check: server runs ${1:0:8}"
            return 0
        fi
        sleep 10
    done
    log "game protocol check failed: $(tail -1 "$STATE/probe.err")"
    return 1
}

rollback() { # reason
    trap - ERR
    set +e          # from here on every step is checked by hand: never stop half-way
    log "ROLLBACK: $1"
    docker logs --tail 60 "$CONTAINER" 2>&1 | sed 's/^/    /'
    dc stop server
    if [[ -z $PREV_IMAGE ]]; then
        fail "$1 (no previous version to roll back to)"
    fi
    if [[ -n $BACKUP && -s $BACKUP ]]; then
        rm -rf "$ROOT/userdata.failed"
        if ! mv "$ROOT/userdata" "$ROOT/userdata.failed"; then
            log "RESTORE FAILED: cannot move userdata aside; starting the previous version on it"
        elif tar -xzf "$BACKUP" --numeric-owner -C "$ROOT"; then
            log "userdata restored from $BACKUP (the failed version's data: $ROOT/userdata.failed)"
        else
            rm -rf "$ROOT/userdata" && mv "$ROOT/userdata.failed" "$ROOT/userdata"
            log "RESTORE FAILED: cannot unpack $BACKUP; starting the previous version on the current userdata"
        fi
    fi
    echo "VELOREN_IMAGE=$PREV_IMAGE" >"$ROOT/.env.new" && mv "$ROOT/.env.new" "$ROOT/.env"
    local prev_sha
    prev_sha=$(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$PREV_IMAGE" 2>/dev/null || true)
    if dc up -d server && wait_healthy && { [[ -z $prev_sha ]] || version_ok "$prev_sha"; }; then
        fail "$1; rolled back to ${PREV_IMAGE#*:}, it is running"
    fi
    fail "$1; ROLLBACK TO ${PREV_IMAGE#*:} ALSO FAILED, server is down: check $LOG"
}

log "deploying $GH_REPO@$SHA (track: $TRACK); running now: ${deployed:-nothing}"
gh_status pending "Building server..."

IMAGE=$IMAGE_REPO:$SHORT
image_of() { # image -> true if it exists and was built from $SHA with $SERVER_PROFILE
    local rev prof
    rev=$(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$1" 2>/dev/null) || return 1
    prof=$(docker image inspect -f '{{index .Config.Labels "org.veloren.cargo-profile"}}' "$1" 2>/dev/null)
    [[ $rev == "$SHA" && ${prof:-release} == "$SERVER_PROFILE" ]]
}
for repo in $REUSE_REPOS; do
    if ! image_of "$IMAGE" && image_of "$repo:$SHORT"; then
        docker tag "$repo:$SHORT" "$IMAGE"
        log "reusing $repo:$SHORT (same commit, built by another instance)"
    fi
done
if image_of "$IMAGE"; then
    log "image $IMAGE for this commit already exists, skipping the build"
else
    # --- source ---------------------------------------------------------------------------------
    [[ -d $SRC/.git ]] || git clone "$REPO_URL" "$SRC"
    # --force: a tag that was moved on GitHub (e.g. a release candidate set again) is updated too
    git -C "$SRC" fetch --prune --force --tags origin
    git -C "$SRC" cat-file -e "$SHA^{commit}" 2>/dev/null || git -C "$SRC" fetch origin "$SHA"
    [[ $(git -C "$SRC" cat-file -t "$SHA") == commit ]] || fail "${SHA:0:12} is not a commit"
    git -C "$SRC" checkout --force --detach "$SHA"
    git -C "$SRC" clean -ffdxq
    cd "$SRC"
    # The version the server reports to clients (they compare hash + commit time). Set explicitly:
    # common/build.rs has no rerun-if directives, so on an incremental build in which common/
    # did not change it would keep the previous commit's hash. rustc tracks this variable.
    tag=$(git describe --exact-match --tags HEAD 2>/dev/null || true)
    export VELOREN_GIT_VERSION="$tag/${SHA:0:8}/$(git log -1 --format=%ct HEAD)"
    log "version: $VELOREN_GIT_VERSION"

    # --- build ----------------------------------------------------------------------------------
    rustup toolchain install >/dev/null 2>&1 || rustup toolchain install   # version from rust-toolchain
    start=$SECONDS
    if ! nice -n 19 cargo build --profile "$SERVER_PROFILE" --locked -p veloren-server-cli -j "$JOBS"; then
        fail "cargo build failed (see $LOG)"
    fi
    log "cargo build ok in $((SECONDS - start))s"
    grep -qaF -- "/${SHA:0:8}/" "$CARGO_TARGET_DIR/$SERVER_PROFILE/veloren-server-cli" \
        || fail "the built server does not carry commit ${SHA:0:8} (stale build?); the running server was not touched"

    rm -rf "$CTX" && mkdir -p "$CTX/assets"
    cp "$CARGO_TARGET_DIR/$SERVER_PROFILE/veloren-server-cli" "$CTX/"
    cp -a assets/common assets/server assets/world "$CTX/assets/"
    cp server-cli/Dockerfile "$CTX/Dockerfile"
    if ! docker build -t "$IMAGE" \
            --label org.opencontainers.image.source="https://github.com/$GH_REPO" \
            --label org.opencontainers.image.revision="$SHA" \
            --label org.veloren.cargo-profile="$SERVER_PROFILE" \
            "$CTX"; then
        fail "docker build failed (see $LOG)"
    fi
    rm -rf "$CTX"
fi

# --- swap -----------------------------------------------------------------------------------
gh_status pending "Restarting server..."
SWAP=1
dc stop server 2>/dev/null || true            # graceful: SIGUSR1 + countdown for players online
if [[ -d $ROOT/userdata ]]; then
    BACKUP=$BACKUPS/userdata-$(date -u +%Y%m%dT%H%M%SZ)-before-$SHORT.tar.gz
    tar -czf "$BACKUP.part" --numeric-owner -C "$ROOT" userdata
    # Verify before going on: the archive must be readable and hold the characters database.
    tar -tzf "$BACKUP.part" >"$STATE/backup.list"
    if [[ -f $ROOT/userdata/server/saves/db.sqlite ]] && ! grep -qx 'userdata/server/saves/db.sqlite' "$STATE/backup.list"; then
        rm -f "$BACKUP.part"
        rollback "backup check failed: db.sqlite is not in the archive"
    fi
    mv "$BACKUP.part" "$BACKUP"
    log "userdata backup: $BACKUP ($(wc -l <"$STATE/backup.list") entries, $(du -h "$BACKUP" | cut -f1))"
fi
echo "VELOREN_IMAGE=$IMAGE" >"$ROOT/.env.new" && mv "$ROOT/.env.new" "$ROOT/.env"

log "starting $IMAGE, waiting for it to accept connections..."
if ! { dc up -d server && wait_healthy; }; then
    rollback "new server did not become healthy"
fi
if ! version_ok "$SHA"; then
    rollback "new server does not report commit ${SHA:0:8} over the game protocol"
fi

trap - ERR
SWAP=0
echo "$SHA" >"$STATE/deployed_sha"
echo "$IMAGE" >"$STATE/deployed_image"
rm -f "$STATE/failed_sha"
echo "$(date -u +%FT%TZ) $SHA $IMAGE" >>"$STATE/history.log"
log "deployed $IMAGE"
gh_status success "Deployed ${SHORT} to the server"
post_deploy

# --- cleanup --------------------------------------------------------------------------------
rm -rf "$ROOT/userdata.failed"
docker image ls "$IMAGE_REPO" --format '{{.Repository}}:{{.Tag}}' | tail -n +$((KEEP_IMAGES + 1)) \
    | xargs -r docker rmi >/dev/null 2>&1 || true
ls -1t "$BACKUPS"/userdata-*.tar.gz 2>/dev/null | tail -n +$((KEEP_BACKUPS + 1)) | xargs -r rm -f || true
ls -1t "$LOGS"/*.log 2>/dev/null | tail -n +$((KEEP_LOGS + 1)) | xargs -r rm -f || true

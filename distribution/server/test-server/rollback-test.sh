#!/usr/bin/env bash
# Checks the automatic rollback of deploy.sh on the TEST server (never touches the main server).
# Two failed updates are simulated on top of the currently running test server version A:
#   1. crash:   the new version damages the characters DB and the configs, then exits;
#   2. version: the new version starts fine but reports a different commit over the game protocol.
# Expected each time: deploy.sh exits with an error, userdata is restored from the backup it made
# before the update (DB and configs byte-identical, SQLite integrity ok), version A runs again and
# answers over the game protocol, the failed commit is recorded and not retried.
#
#   rollback-test.sh            (as root, test server must be running: veloren-test status)
set -uo pipefail

ROOT=/opt/veloren-test
export DEPLOY_ENV=$ROOT/deploy.env
DEPLOY=${DEPLOY:-/opt/veloren/scripts/deploy.sh}
PROBE=/opt/veloren/scripts/probe.py
source "$DEPLOY_ENV"
STATE=$ROOT/state
A=$(cat "$STATE/deployed_sha")
A_IMAGE=$(cat "$STATE/deployed_image")
[[ -n $A && -n $A_IMAGE ]] || { echo "the test server has no deployed version"; exit 1; }
systemctl stop veloren-test-cd 2>/dev/null || true      # the watcher must not interfere
pass=0 failc=0
ok() { echo "  ok    $*"; pass=$((pass + 1)); }
bad() { echo "  FAIL  $*"; failc=$((failc + 1)); }
expect() { local d=$1; shift; if "$@"; then ok "$d"; else bad "$d"; fi; }

snapshot() { # dir: copy of the data that must survive (server stopped by deploy.sh before backup)
    rm -rf "$1" && mkdir -p "$1"
    cp -a "$ROOT/userdata/server/server_config" "$1/"
}
db_report() { # db file -> "integrity; table:rows ..."
    python3 -I - "$1" <<'EOF'
import sqlite3, sys
c = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
ic = c.execute("PRAGMA integrity_check").fetchone()[0]
rows = []
for (t,) in c.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name"):
    q = 'SELECT count(*) FROM "%s"' % t
    rows.append("%s:%d" % (t, c.execute(q).fetchone()[0]))
print(ic, " ".join(rows))
EOF
}

run_case() { # name, fake image to deploy
    local name=$1 image=$2 fake rc log backup
    fake=$(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$image")
    echo "== case: $name (deploying ${fake:0:12} over ${A:0:12})"
    snapshot /tmp/rollback-test-before
    echo "$fake" >"$STATE/target"
    start=$SECONDS
    HEALTH_TIMEOUT=${HEALTH_TIMEOUT:-300} "$DEPLOY" >/tmp/rollback-test-$name.log 2>&1; rc=$?
    echo "  deploy.sh exit $rc after $((SECONDS - start)) s; log: /tmp/rollback-test-$name.log"
    log=/tmp/rollback-test-$name.log
    expect "deploy reported failure" test $rc -ne 0
    expect "rollback happened" grep -q 'ROLLBACK:' "$log"
    expect "previous version confirmed running after rollback" grep -q "rolled back to ${A_IMAGE#*:}, it is running" "$log"
    expect "running image is $A_IMAGE again" test "$(docker inspect -f '{{.Config.Image}}' veloren-test-server)" = "$A_IMAGE"
    expect "game protocol reports ${A:0:8}" \
        bash -c "python3 '$PROBE' 127.0.0.1 '$GAME_PORT' --expect-hash '${A:0:8}' --timeout 10 >/dev/null 2>&1"
    expect "deployed_sha still ${A:0:12}" test "$(cat "$STATE/deployed_sha")" = "$A"
    expect "failed commit recorded (not retried)" test "$(cat "$STATE/failed_sha")" = "$fake"
    backup=$(grep -o "userdata backup: [^ ]*" "$log" | cut -d' ' -f3)
    expect "backup made before the update: ${backup##*/}" test -s "$backup"
    expect "backup holds the characters DB" bash -c "tar -tzf '$backup' | grep -qx userdata/server/saves/db.sqlite"
    expect "configs byte-identical to before (settings, admins, banlist, whitelist)" \
        diff -r /tmp/rollback-test-before/server_config "$ROOT/userdata/server/server_config"
    expect "no file left by the failed version" test ! -e "$ROOT/userdata/FAILED_VERSION_WAS_HERE"
    local now bak
    now=$(db_report "$ROOT/userdata/server/saves/db.sqlite")
    tar -xzf "$backup" -C /tmp userdata/server/saves/db.sqlite --transform 's|.*|rollback-test-db.sqlite|'
    bak=$(db_report /tmp/rollback-test-db.sqlite)
    expect "characters DB: integrity ok and same rows as in the backup ($now)" test "$now" = "$bak" -a "${now%% *}" = ok
    expect "data of the failed version kept aside for analysis" test -d "$ROOT/userdata.failed"
    if [[ $name == crash ]]; then
        expect "the failed version really had damaged the DB and configs (in userdata.failed)" \
            grep -qx CORRUPTED "$ROOT/userdata.failed/server/saves/db.sqlite" "$ROOT/userdata.failed/server/server_config/admins.ron"
    fi
}

# Case 1: an image of a fake commit whose server damages the data and dies.
F1=$(printf 'dead%.0s' {1..10})
docker build -q -t "$IMAGE_REPO:${F1:0:12}" --label org.opencontainers.image.revision="$F1" - >/dev/null <<EOF
FROM $A_IMAGE
ENTRYPOINT ["/bin/bash", "-c", "echo CORRUPTED > /opt/userdata/server/saves/db.sqlite; echo CORRUPTED > /opt/userdata/server/server_config/settings.ron; echo CORRUPTED > /opt/userdata/server/server_config/admins.ron; touch /opt/userdata/FAILED_VERSION_WAS_HERE; sleep 5; exit 3"]
EOF
run_case crash "$IMAGE_REPO:${F1:0:12}"

# Case 2: the real server of version A, labelled as another commit: healthy, wrong version.
F2=$(printf 'beef%.0s' {1..10})
docker build -q -t "$IMAGE_REPO:${F2:0:12}" --label org.opencontainers.image.revision="$F2" - >/dev/null <<EOF
FROM $A_IMAGE
EOF
run_case version "$IMAGE_REPO:${F2:0:12}"

# Clean up: back to following version A, test images removed.
echo "$A" >"$STATE/target"; rm -f "$STATE/failed_sha"
docker rmi "$IMAGE_REPO:${F1:0:12}" "$IMAGE_REPO:${F2:0:12}" >/dev/null 2>&1 || true
rm -rf /tmp/rollback-test-before /tmp/rollback-test-db.sqlite
systemctl start veloren-test-cd 2>/dev/null || true
echo "== $pass checks passed, $failc failed"
(( failc == 0 ))

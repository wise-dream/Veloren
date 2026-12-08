#!/usr/bin/env bash
# Installs or updates the release distribution on the game server (run as root from a checkout of
# the repository; safe to re-run, it is how site and tool changes are deployed):
#
#   sudo distribution/server/install.sh
#
# What it does:
#   /opt/veloren/dist/bin/vdist      the release tool (vdist.py), also linked as /usr/local/bin/vdist
#   /opt/veloren/dist/site/          site template, renderer and static files (distribution/site)
#   /opt/veloren/dist/release.env    release settings (distribution/release.env)
#   /opt/veloren/dist/public/        nginx document root (rendered by vdist; downloads live here)
#   /opt/veloren/dist/state/         releases.json, server_target (not served)
#   nginx: sites-available/veloren-dist + snippets/veloren-dist-*.conf; one HTTPS server block per
#          domain in DOMAINS that already has a Let's Encrypt certificate
#   systemd: vdist-sync.timer (every 2 min), vdist-status.timer (every minute)
#   game server CD: /opt/veloren/scripts/deploy.sh (distribution/server/game/deploy.sh); the running
#          veloren-cd.service picks the new file up at its next poll
#   test server (TEST_SERVER=0 to skip): /opt/veloren-test (compose, deploy.env, own userdata seeded
#          once from the main server's configs), /usr/local/bin/veloren-test, veloren-test-cd.service
set -euo pipefail

DOMAINS=${DOMAINS:-"veloren.wise-dream.site veldria.wise-dream.site 95-216-13-167.sslip.io"}
DIST=/opt/veloren/dist
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)

[[ $EUID -eq 0 ]] || { echo "run as root" >&2; exit 1; }
log() { printf '\e[32m==>\e[0m %s\n' "$*"; }

nginx_site() { # nginx config of the site: one HTTPS block per name in DOMAINS that has a certificate
    log "nginx"
    install -m 0644 "$HERE/nginx/veloren-dist-site.conf" /etc/nginx/snippets/veloren-dist-site.conf
    install -m 0644 "$HERE/nginx/veloren-dist-headers.conf" /etc/nginx/snippets/veloren-dist-headers.conf
    blocks=""
    for d in $DOMAINS; do
        if [[ -s /etc/letsencrypt/live/$d/fullchain.pem ]]; then
            blocks+=$(sed "s/@DOMAIN@/$d/g" "$HERE/nginx/https-block.conf.in")$'\n'
            echo "    https://$d/"
        else
            echo "    $d: no certificate yet (see distribution/README.md, 'Домен'), HTTP->HTTPS redirect only"
        fi
    done
    [[ -n $blocks ]] || { echo "no domain has a certificate" >&2; exit 1; }
    conf=$(sed -e "s/@ALL_DOMAINS@/$DOMAINS/" "$HERE/nginx/veloren-dist.conf.in")
    conf=${conf/@HTTPS_BLOCKS@/$blocks}
    printf '%s\n' "$conf" >/etc/nginx/sites-available/veloren-dist.new
    mv /etc/nginx/sites-available/veloren-dist.new /etc/nginx/sites-available/veloren-dist
    ln -sfn /etc/nginx/sites-available/veloren-dist /etc/nginx/sites-enabled/veloren-dist
    if ! nginx -t 2>/tmp/veloren-dist-nginx-test.log; then
        cat /tmp/veloren-dist-nginx-test.log >&2
        rm -f /etc/nginx/sites-enabled/veloren-dist
        echo "nginx config test failed: veloren-dist disabled again, other sites untouched" >&2
        exit 1
    fi
    systemctl reload nginx
}

# Only the nginx part, e.g. after a certificate for a new name (add-domain.sh): install.sh --nginx
if [[ ${1:-} == --nginx ]]; then nginx_site; exit 0; fi

log "files in $DIST"
install -d -m 0755 "$DIST" "$DIST/bin" "$DIST/public" "$DIST/public/downloads" "$DIST/state" "$DIST/staging"
install -m 0755 "$HERE/vdist.py" "$DIST/bin/vdist"
ln -sfn "$DIST/bin/vdist" /usr/local/bin/vdist
install -m 0644 "$REPO/distribution/release.env" "$DIST/release.env"
tmp=$(mktemp -d "$DIST/.site-XXXXXX")
cp -a "$REPO/distribution/site/." "$tmp/"
rm -rf "$tmp/tools" "$tmp/__pycache__"
find "$tmp" -type d -exec chmod 0755 {} + && find "$tmp" -type f -exec chmod 0644 {} +
chmod 0755 "$tmp"
rm -rf "$DIST/site.old"
[[ -d $DIST/site ]] && mv "$DIST/site" "$DIST/site.old"
mv "$tmp" "$DIST/site"
rm -rf "$DIST/site.old"

nginx_site

log "systemd timers"
for unit in vdist-sync.service vdist-sync.timer vdist-status.service vdist-status.timer; do
    install -m 0644 "$HERE/systemd/$unit" "/etc/systemd/system/$unit"
done
systemctl daemon-reload
systemctl enable --now vdist-sync.timer vdist-status.timer

log "game server deploy script"
# Deletes all characters of a server at a release that starts the world over (both servers use it)
install -m 0755 "$HERE/game/purge-characters.py" /opt/veloren/scripts/purge-characters.py
if ! cmp -s "$HERE/game/deploy.sh" /opt/veloren/scripts/deploy.sh; then
    [[ -f /opt/veloren/scripts/deploy.sh ]] && cp -p /opt/veloren/scripts/deploy.sh "/opt/veloren/scripts/deploy.sh.bak-$(date -u +%Y%m%d%H%M%S)"
    # New inode: a deploy that is running right now keeps reading its old copy.
    install -m 0755 "$HERE/game/deploy.sh" /opt/veloren/scripts/deploy.sh.new
    mv /opt/veloren/scripts/deploy.sh.new /opt/veloren/scripts/deploy.sh
    echo "    updated /opt/veloren/scripts/deploy.sh (previous copy: deploy.sh.bak-*)"
fi

if [[ ${TEST_SERVER:-1} == 1 ]]; then
    log "test game server (/opt/veloren-test, port 14104)"
    T=/opt/veloren-test
    install -d -m 0755 "$T" "$T/state" "$T/logs" "$T/backups"
    install -m 0644 "$HERE/test-server/compose.yaml" "$T/compose.yaml"
    install -m 0644 "$HERE/test-server/deploy.env" "$T/deploy.env"
    install -m 0755 "$HERE/test-server/rollback-test.sh" "$T/rollback-test.sh"
    install -m 0755 "$HERE/test-server/veloren-test" /usr/local/bin/veloren-test
    install -m 0644 "$HERE/test-server/veloren-test-cd.service" /etc/systemd/system/veloren-test-cd.service
    if [[ ! -d $T/userdata ]]; then     # first install: configs (not world, not characters) from the main server
        P=/opt/veloren/userdata
        install -d -m 0750 -o 14004 -g 14004 "$T/userdata" "$T/userdata/server" "$T/userdata/server/server_config" "$T/userdata/server-cli"
        install -d -m 0755 -o 14004 -g 14004 "$T/maps"
        cp -p "$P/server-cli/settings.ron" "$T/userdata/server-cli/"
        for f in admins.ron banlist.ron whitelist.ron server_physics_force.ron; do
            [[ -f $P/server/server_config/$f ]] && cp -p "$P/server/server_config/$f" "$T/userdata/server/server_config/"
        done
        python3 - "$P/server/server_config/settings.ron" "$T/userdata/server/server_config/settings.ron" <<'PY'
import re, sys
s = open(sys.argv[1]).read()
s = re.sub(r'server_name: "[^"]*"', 'server_name: "Veldria · Тест"', s)
s = re.sub(r'max_players: \d+', 'max_players: 10', s)
# Own login server of the test world (service `auth` in test-server/compose.yaml)
s = re.sub(r'auth_server_address: [^\n]*', 'auth_server_address: Some("https://veloren.wise-dream.site:14110"),', s)
s = s.replace('map_file: None', 'map_file: Some(LoadOrGenerate(name: "test-world-9", opts: (x_lg: 9, '
              'y_lg: 9, scale: 2.0, map_kind: Square, erosion_quality: 1.0), overwrite: false))')
open(sys.argv[2], "w").write(s)
PY
        install -m 0644 -o 14004 -g 14004 "$HERE/test-server/description.ron" "$T/userdata/server/server_config/description.ron"
        chown 14004:14004 "$T/userdata/server/server_config/settings.ron"
    fi
    # Test login server: own data, certificate of the site domain (renewed by certbot's hook), and
    # the program of this branch, built as veloren-auth:test (never the main server's image)
    install -d -m 0750 -o 14010 -g 14010 "$T/auth" "$T/auth/data"
    install -d -m 0755 "$T/auth-src"
    install -m 0644 "$HERE/auth/authd.py" "$HERE/auth/test_authd.py" "$HERE/auth/Dockerfile" "$T/auth-src/"
    install -m 0755 "$HERE/test-server/auth-cert-hook.sh" "$T/auth-cert-hook.sh"
    RENEWAL=/etc/letsencrypt/renewal/veloren.wise-dream.site.conf
    if [[ -f $RENEWAL ]]; then
        grep -q '^renew_hook' "$RENEWAL" || sed -i '/^\[renewalparams\]/a renew_hook = /opt/veloren-test/auth-cert-hook.sh' "$RENEWAL"
        [[ -f $T/auth/tls/fullchain.pem ]] || "$T/auth-cert-hook.sh"
    fi
    if [[ ! -d $T/src/.git ]]; then     # local clone: no second 1.2 GB download
        git clone -q /opt/veloren/src "$T/src" && git -C "$T/src" remote set-url origin https://github.com/wise-dream/veloren.git
    fi
    systemctl daemon-reload
    systemctl enable -q --now veloren-test-cd.service
    docker build -q -t veloren-auth:test "$T/auth-src"     # runs the login server's tests too
    docker compose --project-directory "$T" -f "$T/compose.yaml" up -d auth
    echo "    veloren-test status | veloren-test deploy <ref> | veloren-test follow dev"
    echo "    test login server: players create accounts in the game; veloren-test auth list|passwd NAME"
fi

log "render"
"$DIST/bin/vdist" status
"$DIST/bin/vdist" render
log "done: vdist list | systemctl list-timers 'vdist-*' | journalctl -u vdist-sync"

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
set -euo pipefail

DOMAINS=${DOMAINS:-"95-216-13-167.sslip.io game.wise-dream.site"}
DIST=/opt/veloren/dist
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)

[[ $EUID -eq 0 ]] || { echo "run as root" >&2; exit 1; }
log() { printf '\e[32m==>\e[0m %s\n' "$*"; }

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

log "systemd timers"
for unit in vdist-sync.service vdist-sync.timer vdist-status.service vdist-status.timer; do
    install -m 0644 "$HERE/systemd/$unit" "/etc/systemd/system/$unit"
done
systemctl daemon-reload
systemctl enable --now vdist-sync.timer vdist-status.timer

log "render"
"$DIST/bin/vdist" status
"$DIST/bin/vdist" render
log "done: vdist list | systemctl list-timers 'vdist-*' | journalctl -u vdist-sync"

#!/usr/bin/env bash
# certbot deploy hook, registered ONLY for the veloren.wise-dream.site certificate
# (/etc/letsencrypt/renewal/veloren.wise-dream.site.conf, renew_hook): copies the renewed
# certificate for the TEST login server and restarts that one container. Installed as
# /opt/veloren-test/auth-cert-hook.sh by distribution/server/install.sh.
set -euo pipefail
LIVE=/etc/letsencrypt/live/veloren.wise-dream.site
DST=/opt/veloren-test/auth/tls
install -d -m 700 -o 14010 -g 14010 "$DST"
install -m 600 -o 14010 -g 14010 "$LIVE/fullchain.pem" "$DST/fullchain.pem"
install -m 600 -o 14010 -g 14010 "$LIVE/privkey.pem" "$DST/privkey.pem"
if [[ "$(docker inspect -f '{{.State.Status}}' veloren-test-auth 2>/dev/null)" == running ]]; then
    docker restart veloren-test-auth >/dev/null
fi
logger -t veloren-test-auth-cert "certificate deployed to $DST"

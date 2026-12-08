#!/usr/bin/env bash
# Adds a name to the site once its DNS record exists: waits until the name's A record points at
# this machine, gets a Let's Encrypt certificate and rebuilds the site's nginx config
# (install.sh --nginx). The DNS record itself is made by hand at the registrar
# (distribution/README.md, "Домен").
#
#   sudo distribution/server/add-domain.sh NAME [HOURS]
#
# NAME must already be in DOMAINS in install.sh, or the next install.sh run would drop it. The
# script waits up to HOURS (default 48) for DNS, so it can be started before the record is made
# and left running:
#   systemd-run --unit add-domain-NAME distribution/server/add-domain.sh NAME
#   journalctl -u add-domain-NAME -f
set -euo pipefail

NAME=${1:?usage: add-domain.sh NAME [HOURS]}
HOURS=${2:-48}
HERE=$(cd "$(dirname "$0")" && pwd)
[[ $EUID -eq 0 ]] || { echo "run as root" >&2; exit 1; }
grep -q "^DOMAINS=.*[\" ]$NAME[\" ]" "$HERE/install.sh" \
    || { echo "add $NAME to DOMAINS in install.sh first" >&2; exit 1; }

# Ask the zone's own name server: the local resolver may cache "no such name" for a while.
zone=${NAME#*.}
ns=$(dig +short NS "$zone" | head -1)
points_here() {
    local a
    a=$(dig +short ${ns:+"@$ns"} "$NAME" A | tail -1)
    [[ -n $a ]] && hostname -I | tr ' ' '\n' | grep -qxF "$a"
}
deadline=$((SECONDS + HOURS * 3600))
echo "waiting for an A record of $NAME pointing at $(hostname -I | cut -d' ' -f1) (asking ${ns:-the local resolver})"
until points_here; do
    ((SECONDS < deadline)) || { echo "no A record of $NAME pointing here after $HOURS h" >&2; exit 1; }
    sleep 60
done
echo "$NAME points here"

# Let's Encrypt resolves the name itself: give the record a minute to reach the other name servers.
sleep 60
if [[ ! -s /etc/letsencrypt/live/$NAME/fullchain.pem ]]; then
    certbot certonly --nginx --non-interactive --keep-until-expiring -d "$NAME"
fi
"$HERE/install.sh" --nginx
curl -fsS -o /dev/null "https://$NAME/" && echo "https://$NAME/ is up"

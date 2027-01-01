#!/bin/sh
set -eu
: "${VR_NGINX_SITE:?Set VR_NGINX_SITE to the Nginx site file}"
cd "$(dirname "$0")"
sha256sum -c checksums
install -d -m 755 /opt/voicerust
install -m 755 vrshare /opt/voicerust/vrshare
ln -sf /opt/voicerust/vrshare /usr/local/sbin/vr-share
install -m 644 voicerust-share.service /etc/systemd/system/voicerust-share.service
systemctl daemon-reload
systemctl enable voicerust-share
systemctl restart voicerust-share
sleep 1
systemctl is-active voicerust-share
test "$(curl -s -d '{"kind":"voice"}' -o /dev/null -w '%{http_code}' http://127.0.0.1:18750/voicerust/share/v1/list)" = 200
limits=/etc/nginx/conf.d/voicerust-share-limits.conf
route=/etc/nginx/snippets/voicerust-share.conf
# A broken Nginx would stop every site on this host, so everything can go back.
for f in "$limits" "$route"; do
    if test -f "$f"; then cp -p "$f" "$(basename "$f").backup"; fi
done
site=$VR_NGINX_SITE
cp -p "$site" nginx-site.backup
restore() {
    cp -p nginx-site.backup "$site"
    for f in "$limits" "$route"; do
        if test -f "$(basename "$f").backup"; then cp -p "$(basename "$f").backup" "$f"; else rm -f "$f"; fi
    done
    nginx -t && systemctl reload nginx
    echo "Nginx was restored. The sharing service runs, but is not public." >&2
    exit 1
}
install -m 644 limits.conf "$limits"
install -m 644 route.conf "$route"
python3 - "$site" <<'PY' || restore
from pathlib import Path
import sys
site=Path(sys.argv[1])
s=site.read_text()
anchor="    ssl_certificate /etc/letsencrypt/live/cdn.finty.space/fullchain.pem;"
assert s.count(anchor)==1
directive="    include /etc/nginx/snippets/voicerust-share.conf;"
if directive not in s:
    site.write_text(s.replace(anchor, directive+"\n"+anchor))
PY
nginx -t && systemctl reload nginx || restore
echo "Installed. Try: vr-share list"

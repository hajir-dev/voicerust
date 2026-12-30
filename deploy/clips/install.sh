#!/bin/sh
set -eu
: "${VR_NGINX_SITE:?Set VR_NGINX_SITE to the Nginx site file}"
cd "$(dirname "$0")"
sha256sum -c checksums
install -d -m 755 /opt/voicerust /etc/voicerust
mkdir -p /etc/voicerust/builds
install -m 755 vr-build /usr/local/sbin/vr-build
install -m 755 vrclips /opt/voicerust/vrclips
getent group vrclipread >/dev/null || groupadd --system vrclipread
install -m 640 -g vrclipread pack.bin /opt/voicerust/pack.bin
install -m 644 voicerust-clips.service /etc/systemd/system/voicerust-clips.service
systemctl daemon-reload
systemctl enable voicerust-clips
systemctl restart voicerust-clips
sleep 1
systemctl is-active voicerust-clips
test "$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:18749/voicerust/v1/pack)" = 404
install -m 644 limits.conf /etc/nginx/conf.d/voicerust-limits.conf
install -m 644 route.conf /etc/nginx/snippets/voicerust-clips.conf
site=$VR_NGINX_SITE
cp -p "$site" nginx-site.backup
python3 - "$site" <<'PY'
from pathlib import Path
import sys
site=Path(sys.argv[1])
s=site.read_text()
anchor="    ssl_certificate /etc/letsencrypt/live/cdn.finty.space/fullchain.pem;"
assert s.count(anchor)==1
directive="    include /etc/nginx/snippets/voicerust-clips.conf;"
if directive not in s:
    site.write_text(s.replace(anchor, directive+"\n"+anchor))
PY
if ! nginx -t || ! systemctl reload nginx; then
    cp -p nginx-site.backup "$site"
    exit 1
fi

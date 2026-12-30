#!/bin/bash
# One-time provisioning as root on the VoiceRust host. Argument: deployment public key.
set -euo pipefail
cd "$(dirname "$0")"
pub=$(cat "$1")
[[ "$pub" =~ ^ssh-ed25519[[:space:]][A-Za-z0-9+/=]+$ ]]
base=/srv/voicerust-public
home=/var/lib/vrdeploy
snippet=/etc/nginx/snippets/voicerust-updates.conf
grep -Fq "include $snippet;" "${VR_NGINX_SITE:?Set VR_NGINX_SITE to the Nginx site file}"
if ! id vrdeploy >/dev/null 2>&1; then
    useradd --system --user-group --home-dir "$home" --no-create-home --shell /bin/sh vrdeploy
fi
test "$(getent passwd vrdeploy | cut -d: -f6)" = "$home"
install -d -m755 "$home/.ssh" /opt/voicerust-updates
install -m644 public.hex receive.py /opt/voicerust-updates/
printf 'restrict,command="/usr/bin/timeout 180 /usr/bin/python3 -I /opt/voicerust-updates/receive.py" %s\n' "$pub" > "$home/.ssh/authorized_keys"
chmod 644 "$home/.ssh/authorized_keys"
for dir in "$base" "$base/releases" "$base/downloads" /etc/voicerust/builds; do
    chgrp vrdeploy "$dir"
    chmod 775 "$dir"
done
cp -p "$snippet" route.backup
install -m644 route.conf "$snippet"
if ! nginx -t || ! systemctl reload nginx; then
    cp -p route.backup "$snippet"
    exit 1
fi
if test -f "$base/current/index.html"; then
    mv "$base/current/index.html" ./retired-index.html
fi

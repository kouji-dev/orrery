#!/bin/bash
# The fake Hetzner's `wsl:<distro>` boot backend (fake_hetzner.rs), run as root
# inside a THROWAWAY WSL distro: `wsl -d <distro> -u root -- bash <this file> <command> ...`
# (fake_hetzner.rs and walkthrough.py install it at /usr/local/lib/orrery-fakehz/fakehz.sh).
#
# Every WSL2 distro shares ONE network namespace (the user's own distros
# included), so a server never boots in the distro itself: its ufw policy,
# Docker's rules and the bridge wall would land in every distro. A server is a
# systemd-nspawn machine instead: systemd as PID 1, its own network namespace
# behind a veth, cloud-init at boot reading a NoCloud seed, from Ubuntu's own
# 24.04 cloud image. All that touches the shared namespace: the dummy link
# `rh0` holding the gateway address (removed when `gateway` ends) and one
# `ve-fake-<id>` per running server (gone with it).
#
#   prepare                     the template: Ubuntu's noble cloud image root, SHA256SUMS checked,
#                               the gateway's CA trusted, apt through the gateway's cache
#   create  <id> <seed dir>     a server from the template, seeded (user-data, meta-data,
#                               optional daemon.json; a Windows or Linux path), booted
#   power   <id> off|on|reboot
#   state   <id>                running | off | gone
#   delete  <id>                stop it and remove its disk
#   delete-all                  every server (stack.py down)
#   exec    <id> <cmd...>       a command inside it as root (stdin passed through)
#   gateway <release dir> <python.exe> <forward.py> <port>...
#                               holds the gateway until stdin closes: rh0 = 10.77.255.1, the apt
#                               cache, a registry on :5055, the release over https on :8871, and
#                               each <port> forwarded to 127.0.0.1:<port> on the Windows host
#                               (WSL interop: python.exe <forward.py> per connection)
#   tls                         the gateway's CA and certificate (PEM) on stdout
set -euo pipefail

GW=10.77.255.1
ROOT=/var/lib/orrery-fakehz
TEMPLATE=$ROOT/template
TLS=$ROOT/tls
IMG_BASE=https://cloud-images.ubuntu.com/releases/noble/release
IMG=ubuntu-24.04-server-cloudimg-amd64-root.tar.xz
REGISTRY_IMAGE=registry:2

die() { echo "fakehz: $*" >&2; exit 1; }
machine() { echo "fake-$1"; }
subnet() { echo "10.77.$(( $1 % 250 + 1 ))"; }

# A Windows path (C:\...) or a Linux one.
lpath() { case "$1" in [A-Za-z]:*) wslpath -u "$1" ;; *) echo "$1" ;; esac; }

tls() {
  [ -f "$TLS/cert.pem" ] && return
  command -v openssl >/dev/null || die "openssl is missing"
  mkdir -p "$TLS"
  openssl req -x509 -newkey rsa:2048 -nodes -days 7 -subj "/CN=orrery rehearsal CA" \
    -keyout "$TLS/ca.key" -out "$TLS/ca.pem" -addext basicConstraints=critical,CA:TRUE \
    -addext keyUsage=critical,keyCertSign,cRLSign 2>/dev/null
  openssl req -newkey rsa:2048 -nodes -subj "/CN=$GW" -keyout "$TLS/key.pem" -out "$TLS/cert.csr" 2>/dev/null
  printf 'subjectAltName=IP:%s\nextendedKeyUsage=serverAuth\n' "$GW" > "$TLS/ext"
  openssl x509 -req -in "$TLS/cert.csr" -CA "$TLS/ca.pem" -CAkey "$TLS/ca.key" -CAcreateserial \
    -days 7 -extfile "$TLS/ext" -out "$TLS/cert.pem" 2>/dev/null
}

prepare() {
  tls
  mkdir -p "$ROOT/dl"
  cd "$ROOT/dl"
  [ -f "$IMG" ] || { curl -fsSL -o "$IMG.part" "$IMG_BASE/$IMG" && mv "$IMG.part" "$IMG"; }
  curl -fsSL -o SHA256SUMS "$IMG_BASE/SHA256SUMS"
  grep -E " \*?$IMG\$" SHA256SUMS | sed 's/ \*/  /' | sha256sum -c - >&2 || die "$IMG: checksum mismatch"
  rm -rf "$TEMPLATE.new"
  mkdir -p "$TEMPLATE.new"
  tar -xJf "$IMG" -C "$TEMPLATE.new" --numeric-owner
  local t=$TEMPLATE.new
  # A container has no block devices: the image's root by label would fail the boot.
  : > "$t/etc/fstab"
  # snapd seeds from the store at first boot and holds cloud-init's config stage for it.
  # tpm-udev has no TPM to find in a container.
  for u in snapd.service snapd.socket snapd.seeded.service snapd.apparmor.service tpm-udev.path tpm-udev.service; do
    ln -sf /dev/null "$t/etc/systemd/system/$u"
  done
  # The image's mirror, through the gateway's cache (the server has no route past the gateway).
  echo "Acquire::http::Proxy \"http://$GW:3142\";" > "$t/etc/apt/apt.conf.d/01orrery-rehearsal-mirror"
  printf 'datasource_list: [ NoCloud, None ]\n' > "$t/etc/cloud/cloud.cfg.d/90-orrery-rehearsal.cfg"
  # The release is served over https by the gateway, as the landing site serves it.
  install -m 0644 "$TLS/ca.pem" "$t/usr/local/share/ca-certificates/orrery-rehearsal.crt"
  chroot "$t" update-ca-certificates >/dev/null 2>&1 || die "update-ca-certificates failed in the template"
  rm -rf "$TEMPLATE"
  mv "$TEMPLATE.new" "$TEMPLATE"
  echo "template ready: $TEMPLATE"
}

# The host side of each server's veth gets <subnet>.1/30 as soon as it exists
# (a boot, a reboot and a power on each make a new one).
veth_watch() {
  systemctl is-active --quiet fakehz-veth && return
  systemd-run --quiet --unit=fakehz-veth --collect /bin/bash "$(readlink -f "$0")" veth-loop
}

veth_loop() {
  while true; do
    for l in $(ip -o link show | sed -n 's/^[0-9]*: \(ve-fake-[0-9]*\)@.*/\1/p'); do
      local a; a="$(subnet "${l#ve-fake-}").1/30"
      ip -o addr show dev "$l" | grep -q " $a " || { ip addr replace "$a" dev "$l"; ip link set "$l" up; }
    done
    sleep 0.3
  done
}

start() {
  local m; m=$(machine "$1")
  veth_watch
  machinectl start "$m"
  for _ in $(seq 1 100); do
    [ "$(machinectl show "$m" -p State --value 2>/dev/null)" = running ] && return 0
    sleep 0.2
  done
  die "$m did not start"
}

state() {
  local m; m=$(machine "$1")
  if [ "$(machinectl show "$m" -p State --value 2>/dev/null)" = running ]; then echo running
  elif [ -d "/var/lib/machines/$m" ]; then echo off
  else echo gone; fi
}

stop() {
  local m; m=$(machine "$1")
  machinectl show "$m" >/dev/null 2>&1 || return 0
  machinectl poweroff "$m" || true
  for _ in $(seq 1 300); do machinectl show "$m" >/dev/null 2>&1 || return 0; sleep 0.2; done
  machinectl terminate "$m" || true
  for _ in $(seq 1 100); do machinectl show "$m" >/dev/null 2>&1 || return 0; sleep 0.2; done
  die "$m would not stop"
}

create() {
  local id=$1 seed m d net
  seed=$(lpath "$2")
  m=$(machine "$id"); d=/var/lib/machines/$m; net=$(subnet "$id")
  [ -d "$TEMPLATE" ] || die "no template: run 'prepare' first"
  [ -f "$seed/user-data" ] || die "$seed/user-data is missing"
  stop "$id"
  rm -rf "$d"
  cp -a "$TEMPLATE" "$d"
  install -d -m 0755 "$d/var/lib/cloud/seed/nocloud"
  install -m 0600 "$seed/user-data" "$d/var/lib/cloud/seed/nocloud/user-data"
  install -m 0644 "$seed/meta-data" "$d/var/lib/cloud/seed/nocloud/meta-data"
  # Hetzner's metadata gives the network; here the seed does.
  cat > "$d/var/lib/cloud/seed/nocloud/network-config" <<EOF
version: 2
ethernets:
  host0:
    addresses: [$net.2/30]
    routes:
      - to: default
        via: $net.1
EOF
  [ -f "$seed/daemon.json" ] && install -D -m 0644 "$seed/daemon.json" "$d/etc/docker/daemon.json"
  mkdir -p /etc/systemd/nspawn "/etc/systemd/system/systemd-nspawn@$m.service.d"
  # Docker inside: every capability, the keyring and bpf syscalls, no user namespace.
  cat > "/etc/systemd/nspawn/$m.nspawn" <<EOF
[Exec]
Boot=yes
PrivateUsers=no
Capability=all
SystemCallFilter=@keyring bpf
ResolvConf=off
Timezone=off
LinkJournal=no

[Network]
VirtualEthernet=yes
EOF
  cat > "/etc/systemd/system/systemd-nspawn@$m.service.d/orrery.conf" <<EOF
[Service]
Environment=SYSTEMD_NSPAWN_UNIFIED_HIERARCHY=1
DeviceAllow=/dev/fuse rwm
DeviceAllow=/dev/net/tun rwm
EOF
  systemctl daemon-reload
  start "$id"
  echo "$m"
}

delete() {
  local m; m=$(machine "$1")
  stop "$1"
  rm -rf "/var/lib/machines/$m" "/etc/systemd/nspawn/$m.nspawn" "/etc/systemd/system/systemd-nspawn@$m.service.d"
  systemctl daemon-reload
}

delete_all() {
  local n=0 d
  for d in /var/lib/machines/fake-*; do
    [ -d "$d" ] || continue
    delete "${d##*/fake-}"
    n=$((n + 1))
  done
  systemctl stop fakehz-veth 2>/dev/null || true
  echo "removed $n server(s)"
}

power() {
  case "$2" in
    off) stop "$1" ;;
    on) start "$1" ;;
    reboot) stop "$1"; start "$1" ;;
    *) die "power: off|on|reboot, not $2" ;;
  esac
}

exec_in() {
  local id=$1; shift
  local leader
  leader=$(machinectl show "$(machine "$id")" -p Leader --value 2>/dev/null) || die "$(machine "$id") is not running"
  exec nsenter -t "$leader" -a -- /usr/bin/env -i HOME=/root LANG=C.UTF-8 \
    PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin "$@"
}

gateway() {
  local rel py fwd
  rel=$(lpath "$1"); py=$(lpath "$2"); fwd=$3; shift 3
  tls
  local pids=()
  cleanup() {
    set +e
    for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done
    docker rm -f fakehz-registry >/dev/null 2>&1
    systemctl stop apt-cacher-ng
    ip link del rh0 2>/dev/null
  }
  trap cleanup EXIT
  ip link show rh0 >/dev/null 2>&1 || ip link add rh0 type dummy
  ip addr replace "$GW/32" dev rh0
  ip link set rh0 up
  # The apt cache, on the gateway address only (a 0.0.0.0 listener would be forwarded to Windows).
  printf 'BindAddress: %s\nPort: 3142\n' "$GW" > /etc/apt-cacher-ng/zz-orrery-rehearsal.conf
  systemctl restart apt-cacher-ng
  # The registry (host network: the builder dockerd has no bridge and writes no rule).
  docker rm -f fakehz-registry >/dev/null 2>&1 || true
  mkdir -p "$ROOT/registry"
  docker run -d --name fakehz-registry --network host -e "REGISTRY_HTTP_ADDR=$GW:5055" \
    -v "$ROOT/registry:/var/lib/registry" "$REGISTRY_IMAGE" >/dev/null
  # The release over https, as the landing site serves it.
  python3 - "$rel" "$GW" "$TLS" <<'PY' &
import functools, http.server, ssl, sys
rel, gw, tls = sys.argv[1:4]
h = functools.partial(http.server.SimpleHTTPRequestHandler, directory=rel)
s = http.server.ThreadingHTTPServer((gw, 8871), h)
c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
c.load_cert_chain(f"{tls}/cert.pem", f"{tls}/key.pem")
s.socket = c.wrap_socket(s.socket, server_side=True)
s.serve_forever()
PY
  pids+=($!)
  # The cloud and the relay on the Windows host's loopback, one python.exe per connection.
  for port in "$@"; do
    socat "TCP-LISTEN:$port,bind=$GW,fork,reuseaddr" "EXEC:'$py' -u '$fwd' 127.0.0.1 $port" &
    pids+=($!)
  done
  echo "gateway $GW up: apt :3142, registry :5055, release https :8871, forwards $*"
  cat > /dev/null || true
}

cmd=${1:-}; shift || true
case "$cmd" in
  prepare) prepare ;;
  create) create "$@" ;;
  power) power "$@" ;;
  state) state "$@" ;;
  delete) delete "$@" ;;
  delete-all) delete_all ;;
  exec) exec_in "$@" ;;
  gateway) gateway "$@" ;;
  veth-loop) veth_loop ;;
  tls) tls; cat "$TLS/ca.pem" ;;
  *) die "usage: prepare | create <id> <seed> | power <id> off|on|reboot | state <id> | delete <id> | exec <id> <cmd...> | gateway <release> <python> <forward.py> <port>... | tls" ;;
esac

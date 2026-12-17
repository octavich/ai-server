#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C
home=/var/lib/ai-server
model=qwen4-35b-a3b
version=0.10.0
if [[ -s /etc/ai-server/version ]]; then
  read -r version </etc/ai-server/version
  [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
fi
engine=/opt/betelgeuse-$version
bel=$engine/bin/betelgeuse
base=http://127.0.0.1:8080
die(){ echo "$*" >&2; exit 1; }

fetch_engine(){
  local archive="betelgeuse-$version-linux-x86_64-cuda13.tar.gz"
  local digest=43fb8c3eaad492f60a69ec91c6491f93777a046bc87eec9815c39bbd8c31b9a7
  [[ ! -x $bel || ${1:-} == force ]] || return 0
  if [[ $version != 0.10.0 ]]; then
    digest=$(curl -fsSL --retry 3 "https://api.github.com/repos/Betelgeuse-AI/Betelgeuse/releases/tags/v$version" |
      python -c 'import json,sys; print(next(a["digest"] for a in json.load(sys.stdin)["assets"] if a["name"]==sys.argv[1]))' "$archive")
    [[ $digest =~ ^sha256:[a-f0-9]{64}$ ]] || die "No SHA256"
    digest=${digest#sha256:}
  fi
  mkdir -p /opt
  local stage
  stage=$(mktemp -d /opt/.betel.XXXXXXXX)
  (
    cd "$stage"
    curl -fL --retry 5 -o "$archive" "https://github.com/Betelgeuse-AI/Betelgeuse/releases/download/v$version/$archive"
    echo "$digest  $archive" | sha256sum -c -
    mkdir app
    tar --no-same-owner -xzf "$archive" -C app
    test -x app/bin/betelgeuse && test -x app/bin/bel-server || die "Invalid release"
    chmod 755 app
    if [[ -d $engine ]]; then
      systemctl stop ai-server
      mv "$engine" previous
    fi
    mv app "$engine"
  )
  rm -rf -- "$stage"
}

install_cli() (
  set -e
  local stage digest
  digest=83ce6a380d095070f85694cf2987642c53c0f6ae6981703832d8dfefdf4c4d5a
  install -d -m755 /usr/local/bin
  stage=$(mktemp -d /usr/local/bin/.ai.XXXXXXXX)
  trap 'rm -rf -- "$stage"' EXIT
  curl -fL --retry 3 https://github.com/octavich/ai-server/releases/download/tui-v0.2.0/ai-tui-linux-x86_64 -o "$stage/ai-tui"
  echo "$digest  $stage/ai-tui" | sha256sum -c -
  chmod 755 "$stage/ai-tui"
  install -m755 "$0" "$stage/ai"
  mv -fT "$stage/ai-tui" /usr/local/bin/ai-tui
  mv -fT "$stage/ai" /usr/local/bin/ai
)

setup(){
  [[ $EUID == 0 && -f /etc/arch-release && $(uname -m) == x86_64 && -d /run/systemd/system && ! -d /run/archiso ]] || die "Run with sudo on installed Arch x86_64"
  [[ ${SUDO_USER:-} =~ ^[a-z_][a-z0-9_-]*$ && $SUDO_USER != root ]] || die "Use sudo from your normal account"
  pacman -Q linux >/dev/null || die "Select the linux kernel"
  systemctl is-active --quiet NetworkManager || die "Enable NetworkManager first"
  grep -qw avx2 /proc/cpuinfo || die "AVX2 required"
  grep -m1 'model name' /proc/cpuinfo
  free -h
  (( $(awk '/MemTotal/{print $2}' /proc/meminfo) > 12582912 )) || die "Insufficient RAM"
  if [[ ! -e $home/.ready ]]; then
    (( $(df -BM --output=avail /var/lib | tail -1 | tr -d ' M') > 46080 )) || die "Need 45 GiB free under /var/lib"
  fi
  pacman -Syu --needed --noconfirm nvidia-open nvidia-utils python curl openssl openssh avahi iw ethtool liburing pciutils
  lspci -d 10de: | grep -Ei 'VGA|3D' || die "NVIDIA GPU missing"
  fetch_engine
  if ! id ai-infer &>/dev/null; then
    useradd -r -U -d "$home" -s /usr/bin/nologin ai-infer
  fi
  [[ $(getent passwd ai-infer | cut -d: -f6) == "$home" ]] || die "Account conflict"
  install -d -m 700 -o ai-infer -g ai-infer "$home"
  install -d -m 755 /etc/ai-server /usr/local/bin /etc/ssh/sshd_config.d
  if [[ ! -s /etc/ai-server/key ]]; then
    (umask 077; openssl rand -hex 32 >/etc/ai-server/key)
  fi
  chown root:ai-infer /etc/ai-server/key
  chmod 640 /etc/ai-server/key
  install_cli
  hostnamectl set-hostname ai
  ssh-keygen -A
  cat >/etc/ssh/sshd_config.d/00-ai.conf <<EOF
PermitRootLogin no
AllowUsers $SUDO_USER@192.168.0.0/16 $SUDO_USER@10.0.0.0/8 $SUDO_USER@172.16.0.0/12
AllowTcpForwarding local
PermitOpen 127.0.0.1:8080
EOF
  /usr/bin/sshd -t
  systemctl enable --now avahi-daemon sshd
  systemctl restart sshd
  cat >/etc/systemd/system/ai-server.service <<'UNIT'
[Unit]
Description=Betelgeuse Qwen4
After=network-online.target
Wants=network-online.target
StartLimitIntervalSec=600
StartLimitBurst=5

[Service]
User=ai-infer
SupplementaryGroups=video render
WorkingDirectory=/var/lib/ai-server
Environment=HOME=/var/lib/ai-server
ExecStart=/usr/local/bin/ai _serve
Restart=on-failure
RestartSec=25
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=strict
ProtectHome=yes
ReadWritePaths=/var/lib/ai-server
UMask=0077

[Install]
WantedBy=multi-user.target
UNIT
  systemctl daemon-reload
  systemctl enable ai-server
  systemctl mask hibernate.target hybrid-sleep.target suspend-then-hibernate.target
  mkdir -p /etc/systemd/logind.conf.d
  printf '[Login]\nIdleAction=ignore\n' >/etc/systemd/logind.conf.d/ai.conf
  ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
  echo "Mac: $SUDO_USER@ai.local (IPv4 fallback: $(ip -4 -br address show scope global))"
  echo "Run sudo reboot. Download starts automatically. Follow: ai logs"
}

serve(){
  [[ $(id -un) == ai-infer ]] || die "Service only"
  local gpu
  gpu=$(nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader,nounits)
  echo "$gpu"
  awk -F', ' 'NR==1 && /RTX 3060,/ && $2>=11500 && $3+0>=580 {ok=1} END{exit !ok}' <<<"$gpu" || die "Expected RTX 3060 12GB, driver >=580"
  export LD_LIBRARY_PATH="$engine/lib:$engine/bin"
  if [[ ! -f .ready ]]; then
    "$bel" pull "$model"
    touch .ready
  fi
  if [[ ! -f .tested ]]; then
    (
      for ((i=0; i<180; i++)); do
        if curl -fs --max-time 3 "$base/health" >/dev/null; then
          if probe; then touch .tested; echo "API test OK"; else echo "API test failed"; fi
          exit
        fi
        sleep 5
      done
      echo "API test timed out"
    ) &
  fi
  exec "$bel" serve "$model" --context 4096 --threads 6 --host 127.0.0.1 --port 8080 --no-webui --alias "$model" --api-key-file /etc/ai-server/key
}

probe(){
  local n=${1:-16}
  printf 'Authorization: Bearer %s\n' "$(cat /etc/ai-server/key)" |
    curl -fsS --max-time 300 -H @- -H 'Content-Type: application/json' "$base/v1/chat/completions" \
    -d "{\"model\":\"$model\",\"messages\":[{\"role\":\"user\",\"content\":\"Count from 1 to 100\"}],\"max_tokens\":$n,\"temperature\":0}" |
    python -c 'import sys,json
r=json.load(sys.stdin)
print(r["choices"][0]["message"])
print(r.get("usage"),r.get("timings",{}).get("predicted_per_second","?"),"tok/s")'
}

wake(){
  local dev=${1:?Specify interface} uuid phy
  uuid=$(nmcli -g GENERAL.CON-UUID device show "$dev")
  [[ -n $uuid && $uuid != -- ]] || die "Connect interface first"
  if [[ -d /sys/class/net/$dev/phy80211 ]]; then
    phy=$(basename "$(readlink -f "/sys/class/net/$dev/phy80211")")
    iw phy "$phy" info | grep -i 'wake up on magic packet' || die "No WoWLAN magic packet support"
    nmcli connection modify uuid "$uuid" 802-11-wireless.wake-on-wlan magic
  else
    ethtool "$dev" | grep -E 'Supports Wake-on:.*g' || die "No magic packet support"
    nmcli connection modify uuid "$uuid" 802-3-ethernet.wake-on-lan magic
    ethtool -s "$dev" wol g
  fi
  nmcli device reapply "$dev" || echo "Reconnect or reboot to apply"
  cat "/sys/class/net/$dev/address"
  ip -4 addr show dev "$dev"
}

if [[ ${0##*/} != ai ]]; then
  case ${1:-} in
    --cli-only)
      [[ $EUID == 0 && $(uname -m) == x86_64 && -x /usr/local/bin/ai && -f /etc/systemd/system/ai-server.service ]] || die "Run with sudo on an existing ai-server"
      install_cli
      echo "CLI updated. Run ai"
      ;;
    "") setup ;;
    *) die "Usage: sudo bash install.sh [--cli-only]" ;;
  esac
  exit
fi
if [[ $# == 0 && -t 0 && -t 1 && ${TERM:-dumb} != dumb ]]; then
  exec env LC_ALL=C.UTF-8 /usr/local/bin/ai-tui
fi
case ${1:-help} in
  _serve) serve ;;
  status) systemctl --no-pager status ai-server ;;
  start|stop|restart) sudo systemctl "$1" ai-server ;;
  logs) sudo journalctl -fu ai-server -n 35 ;;
  stats) free -h; nvidia-smi ;;
  models) sudo -Hu ai-infer "$bel" list ;;
  key) sudo cat /etc/ai-server/key ;;
  doctor) nmcli device; df -h "$home"; nvidia-smi; systemctl is-active sshd avahi-daemon ai-server; curl -fsS "$base/health"; echo ;;
  benchmark|test|wake|repair|update)
    if (( EUID )); then exec sudo /usr/local/bin/ai "$@"; fi
    case $1 in
      benchmark) time probe 128 ;;
      test) probe ;;
      wake) wake "${2:-}" ;;
      repair) systemctl stop ai-server; rm -f "$home/.ready" "$home/.tested"; systemctl reset-failed ai-server || true; systemctl start ai-server ;;
      update)
        next=${2:-}
        if [[ -z $next ]]; then
          next=$(curl -fsSL https://api.github.com/repos/Betelgeuse-AI/Betelgeuse/releases/latest |
            python -c 'import json,sys; print(json.load(sys.stdin)["tag_name"].removeprefix("v"))')
        fi
        [[ $next =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Invalid version"
        echo "Betelgeuse $version -> $next"
        version=$next
        engine=/opt/betelgeuse-$version
        bel=$engine/bin/betelgeuse
        fetch_engine
        echo "$version" >/etc/ai-server/version
        rm -f "$home/.tested"
        systemctl restart ai-server
        echo "Check ai logs. Restore original with ai update 0.10.0" ;;
    esac ;;
  *) echo 'ai status|start|stop|restart|logs|stats|models|key|doctor|test|benchmark|wake DEVICE|repair|update' ;;
esac

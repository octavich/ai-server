#!/bin/bash
set -euo pipefail
label=local.ai.betelgeuse
plist="$HOME/Library/LaunchAgents/$label.plist"
domain="gui/$(id -u)"
key="$HOME/.ssh/ai_tunnel"
unload(){ launchctl bootout "$domain/$label" 2>/dev/null || true; }
case ${1:-} in
  wake)
    exec /usr/bin/perl -MSocket -e '
      my ($addr,$broadcast)=@ARGV;
      die "Use wake MAC BROADCAST\n" unless $addr =~ /^(?:[\da-f]{2}:){5}[\da-f]{2}$/i && $broadcast =~ /^(?:\d{1,3}\.){3}\d{1,3}$/;
      $addr =~ s/://g;
      socket(my $s,PF_INET,SOCK_DGRAM,getprotobyname("udp")) or die $!;
      setsockopt($s,SOL_SOCKET,SO_BROADCAST,1) or die $!;
      my $pkt="\xff"x6 . pack("H*",$addr)x16;
      for (1..3) {send($s,$pkt,0,sockaddr_in(9,inet_aton($broadcast))) or die $!}
      print "Sent 3 packets\n";
    ' "${2:-}" "${3:-}" ;;
  remove) unload; rm -f "$plist"; exit ;;
  install) ;;
  *) echo "bash mac.sh install user@ai.local | wake MAC BROADCAST | remove"; exit 1 ;;
esac
target=${2:?user@ai.local}
[[ $target =~ ^[a-z_][a-z0-9_-]*@[a-zA-Z0-9.-]+$ && $HOME =~ ^/Users/[a-zA-Z0-9._-]+$ ]] || exit 1
umask 077
mkdir -p "$HOME/.ssh" "$HOME/Library/LaunchAgents"
if [[ ! -f $key ]]; then ssh-keygen -q -t ed25519 -N '' -C ai-tunnel -f "$key"; fi
printf 'restrict,port-forwarding,permitopen="127.0.0.1:8080",command="/usr/bin/false" %s\n' "$(cat "$key.pub")" |
  ssh -4 -o HostKeyAlgorithms=ssh-ed25519 "$target" 'umask 077; mkdir -p ~/.ssh; touch ~/.ssh/authorized_keys; read -r line && { grep -qxF "$line" ~/.ssh/authorized_keys || echo "$line" >> ~/.ssh/authorized_keys; }'
cat >"$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>$label</string>
<key>ProgramArguments</key><array>
<string>/usr/bin/ssh</string><string>-4NT</string>
<string>-i</string><string>$key</string>
<string>-o</string><string>IdentitiesOnly=yes</string>
<string>-o</string><string>BatchMode=yes</string>
<string>-o</string><string>StrictHostKeyChecking=yes</string>
<string>-o</string><string>ExitOnForwardFailure=yes</string>
<string>-o</string><string>ConnectTimeout=8</string>
<string>-o</string><string>ServerAliveInterval=20</string>
<string>-o</string><string>ServerAliveCountMax=3</string>
<string>-L</string><string>127.0.0.1:8080:127.0.0.1:8080</string>
<string>$target</string></array>
<key>KeepAlive</key><true/><key>ThrottleInterval</key><integer>15</integer>
<key>StandardErrorPath</key><string>$HOME/Library/Logs/ai-tunnel.log</string>
</dict></plist>
EOF
plutil -lint "$plist"
unload
launchctl bootstrap "$domain" "$plist"
echo "API http://127.0.0.1:8080/v1 • qwen4-35b-a3b"
ssh -4 -t "$target" '/usr/local/bin/ai key'

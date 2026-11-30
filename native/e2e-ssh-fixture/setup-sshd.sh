#!/usr/bin/env bash
# Non-root sshd fixture for e2e remote-transport tests (no root required).
# Openssh-server is extracted from a .deb into ~/.zcode-e2e-ssh/root and run as the
# current user on a high port with keypair auth. No SFTP needed (flows use exec).
set -euo pipefail
PORT="${1:-2222}"
DIR="$HOME/.zcode-e2e-ssh"
SSHD="$DIR/root9/usr/sbin/sshd"
mkdir -p "$DIR" "$HOME/.ssh"
[ -x "$SSHD" ] || { echo "sshd not extracted at $SSHD; run the deb-extract step first" >&2; exit 1; }
# host key (user-owned)
[ -f "$DIR/host_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -f "$DIR/host_ed25519"
# client keypair used by the test
[ -f "$DIR/client_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -f "$DIR/client_ed25519"
# authorize the client key for this user
touch "$HOME/.ssh/authorized_keys"
grep -qF "$(cat "$DIR/client_ed25519.pub")" "$HOME/.ssh/authorized_keys" || cat "$DIR/client_ed25519.pub" >> "$HOME/.ssh/authorized_keys"
chmod 700 "$HOME/.ssh"; chmod 600 "$HOME/.ssh/authorized_keys"
# sshd config: high port, user-owned host key, keypair auth only
cat > "$DIR/sshd_config" <<CFG
Port $PORT
ListenAddress 0.0.0.0
HostKey $DIR/host_ed25519
PidFile $DIR/sshd.pid
AuthorizedKeysFile .ssh/authorized_keys
PubkeyAuthentication yes
PasswordAuthentication no
ChallengeResponseAuthentication no
UsePAM no
StrictModes no
CFG
if [ -f "$DIR/sshd.pid" ] && kill -0 "$(cat "$DIR/sshd.pid")" 2>/dev/null; then
  echo "sshd already running pid $(cat "$DIR/sshd.pid")"
else
  mkdir -p /run/sshd 2>/dev/null || true
  "$SSHD" -f "$DIR/sshd_config" -E "$DIR/sshd.log"
  sleep 1
  echo "started sshd pid $(cat "$DIR/sshd.pid") on port $PORT"
fi
ss -tln 2>/dev/null | grep -E ":$PORT\b" || { echo "NOT LISTENING"; tail -20 "$DIR/sshd.log"; exit 1; }
echo "LISTENING on $PORT"
echo "KNOWN_HOSTS_LINES:"
for h in 127.0.0.1 localhost; do
  printf '[%s]:%s %s\n' "$h" "$PORT" "$(cut -d' ' -f1,2 "$DIR/host_ed25519.pub")"
done
echo "CLIENT_PRIVKEY: $DIR/client_ed25519"
echo "REMOTE_USER: $(id -un)"

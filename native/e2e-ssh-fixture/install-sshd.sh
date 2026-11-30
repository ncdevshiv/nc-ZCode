#!/usr/bin/env bash
# Download + extract a monolithic (pre-10.0) OpenSSH sshd into the user home.
set -euo pipefail
DIR="$HOME/.zcode-e2e-ssh"
mkdir -p "$DIR/deb9" "$DIR/root9"
cd "$DIR/deb9"
F="openssh-server_9.6p1-3ubuntu13_amd64.deb"
if [ ! -s "$F" ] || ! dpkg-deb -I "$F" >/dev/null 2>&1; then
  rm -f "$F"
  wget -q "http://archive.ubuntu.com/ubuntu/pool/main/o/openssh/$F"
fi
dpkg-deb -I "$F" >/dev/null && echo "valid deb: $F"
cd "$DIR"
rm -rf root9 && mkdir -p root9
find deb9 -name '*.deb' -exec dpkg -x {} root9/ ';'
echo "=== sshd 9.6 ==="; ls -la root9/usr/sbin/sshd
echo "=== sshd-session (want none) ==="; find root9 -name sshd-session || echo "none (monolithic good)"
echo "=== missing libs ==="; ldd root9/usr/sbin/sshd 2>&1 | grep -i 'not found' || echo "all resolved"

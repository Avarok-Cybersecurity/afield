#!/usr/bin/env bash
# Start an SSH server of our own on this computer and run a command with `board` as an SSH host.
# Needs no rights and leaves the user's own SSH files alone.
#   scripts/test-sshd.sh env AFIELD_TEST_DEVICE=me@board cargo test --test on_device -- --ignored
set -euo pipefail
dir=$(mktemp -d /tmp/afield-sshd.XXXXXX)
port=${PORT:-22722}
stop() {
  kill "$(cat "$dir/pid" 2>/dev/null)" 2>/dev/null || true
  rm -rf "$dir"
}
trap stop EXIT
ssh-keygen -q -t ed25519 -N '' -f "$dir/host" </dev/null
ssh-keygen -q -t ed25519 -N '' -f "$dir/user" </dev/null
cat >"$dir/sshd_config" <<EOF
Port $port
ListenAddress 127.0.0.1
HostKey $dir/host
AuthorizedKeysFile $dir/user.pub
StrictModes no
PasswordAuthentication no
PidFile $dir/pid
EOF
cat >"$dir/ssh_config" <<EOF
Host board
  HostName 127.0.0.1
  Port $port
  IdentityFile $dir/user
  IdentitiesOnly yes
  IdentityAgent none
  UserKnownHostsFile $dir/known
  StrictHostKeyChecking accept-new
EOF
"$(command -v sshd || echo /usr/sbin/sshd)" -f "$dir/sshd_config" -E "$dir/log"
mkdir "$dir/bin"
printf '#!/bin/sh\nexec %s -F %s "$@"\n' "$(command -v ssh)" "$dir/ssh_config" >"$dir/bin/ssh"
chmod +x "$dir/bin/ssh"
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$dir/pid" ] && break; sleep 0.2; done
PATH="$dir/bin:$PATH" "$@" || { status=$?; tail -5 "$dir/log"; exit $status; }

#!/usr/bin/env bash
# Prepare git access on a fresh VPS for the private my-notes repository.
# Run as root in two passes, with the GitHub deploy key added in between:
#   bash vps-git-setup.sh key     # create deploy user + SSH key, print public key
#   bash vps-git-setup.sh clone   # SSH config, auth check, clone, verify
# See deploy/VPS_CONSOLE_STEPS.md, Phase 5.
set -euo pipefail

REPO_USER=my-notes
REPO=git@github.com:azmibasyir/my-notes.git
DEST=/opt/my-notes
SSH_DIR=/home/$REPO_USER/.ssh
KEY=$SSH_DIR/github_my_notes

case "${1:-}" in
	key)
		if ! id -u "$REPO_USER" >/dev/null 2>&1; then
			adduser --disabled-password --gecos "" "$REPO_USER"
			usermod -aG sudo "$REPO_USER"
		fi

		install -d -o "$REPO_USER" -g "$REPO_USER" -m 700 "$SSH_DIR"
		install -d -o "$REPO_USER" -g "$REPO_USER" -m 755 "$DEST"

		if [ ! -f "$KEY" ]; then
			sudo -iu "$REPO_USER" ssh-keygen -t ed25519 -C "my-notes-vps" -f "$KEY" -N ""
		fi
		chown "$REPO_USER:$REPO_USER" "$KEY" "$KEY.pub"
		chmod 600 "$KEY"

		echo "Add this as a read-only deploy key in GitHub (Settings -> Deploy keys):"
		cat "$KEY.pub"
		;;
	clone)
		CONFIG=$SSH_DIR/config
		if [ ! -f "$CONFIG" ]; then
			install -o "$REPO_USER" -g "$REPO_USER" -m 600 /dev/null "$CONFIG"
		fi
		if ! grep -q '^Host github\.com$' "$CONFIG"; then
			cat >> "$CONFIG" <<'EOF'
Host github.com
  IdentityFile ~/.ssh/github_my_notes
  IdentitiesOnly yes
EOF
		fi
		chown "$REPO_USER:$REPO_USER" "$CONFIG"
		chmod 600 "$CONFIG"

		# Exit code 1 is normal for deploy keys; check the message instead.
		AUTH=$(sudo -iu "$REPO_USER" ssh -o StrictHostKeyChecking=accept-new -T git@github.com 2>&1 || true)
		case "$AUTH" in
			*"successfully authenticated"*) ;;
			*)
				echo "$AUTH" >&2
				echo "GitHub authentication failed; register the deploy key first." >&2
				exit 1
				;;
		esac

		if [ -d "$DEST/.git" ]; then
			echo "Already cloned: $DEST"
		else
			sudo -iu "$REPO_USER" git clone "$REPO" "$DEST"
		fi
		sudo -iu "$REPO_USER" git -C "$DEST" log --oneline -1
		;;
	*)
		echo "Usage: $0 {key|clone}" >&2
		exit 2
		;;
esac

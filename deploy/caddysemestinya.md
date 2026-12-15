# Caddyfile for my-notes

Caddy has one job: forward public traffic to the SvelteKit adapter-node process
listening on `127.0.0.1:3000`. The Rust API is reached through the frontend's
`/api/*` proxy and must stay private on `127.0.0.1:8090`.

The active config file is `/etc/caddy/Caddyfile` (owned by `root`). The file in
this repository, `deploy/Caddyfile`, is only a template with a placeholder
domain.

## Common mistakes

| Config | Result |
| --- | --- |
| `root * /var/www/html` + `file_server` | Caddy's welcome page instead of the app |
| `43.133.136.162 { ... }` (VPS IP as site address) | No public CA issues certificates for an IP, so Caddy falls back to its local CA. Look for `issuer:"local"`, `failed to install root certificate`, and browser certificate warnings. HSTS on an IP is also wrong. |
| `notes.example.com { ... }` | Placeholder domain; DNS does not point at this VPS, so certificate issuance fails |
| `reverse_proxy` without `flush_interval -1` | Chat SSE (`/api/chat/events`) gets buffered and is not realtime |

## HTTP test by IP (use this now)

```caddyfile
:80 {
	encode zstd gzip

	header {
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
	}

	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
```

Notes:

- `:80` means no domain and no TLS. The log warning
  `server is listening only on the HTTP port, so no automatic HTTPS will be
  applied` is expected.
- No `Strict-Transport-Security` header: it would force HTTPS on a site that
  only serves HTTP.
- No `root` or `file_server`: those serve static files from disk, not the app.

Apply from a `root` session:

```bash
cp -p /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak.$(date +%Y%m%d%H%M%S)

cat > /etc/caddy/Caddyfile <<'EOF'
:80 {
	encode zstd gzip

	header {
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
	}

	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
EOF

caddy validate --config /etc/caddy/Caddyfile
systemctl restart caddy
```

Alternatively, `bash /tmp/vps-ip-access-setup.sh <VPS_IP>` writes this config,
fixes the env files, and restarts the services.

Matching env values for IP mode:

```text
/etc/my-notes/api.env   CORS_ALLOWED_ORIGINS=http://<VPS_IP>
                        COOKIE_SECURE=false
/etc/my-notes/web.env   ORIGIN=http://<VPS_IP>
```

Then `systemctl restart my-notes-api my-notes-web`.

### Verify

```bash
systemctl status caddy --no-pager
curl -s http://127.0.0.1/ | grep -oE 'Congratulations|<title>[^<]*</title>'
curl -fsS http://127.0.0.1:8090/api/health
```

From the laptop:

```bash
curl -i http://<VPS_IP>/ | head -20
curl -fsS http://<VPS_IP>/api/health
```

The response must be the my-notes app, not "Your web server is working".

## HTTPS with a real domain

Use this only after DNS `A notes.<domain> → <VPS_IP>` exists. Keep the
Cloudflare proxy grey until the certificate is issued.

```caddyfile
notes.example.com {
	encode zstd gzip

	header {
		Strict-Transport-Security "max-age=31536000"
		X-Content-Type-Options "nosniff"
		Referrer-Policy "strict-origin-when-cross-origin"
	}

	reverse_proxy 127.0.0.1:3000 {
		flush_interval -1
	}
}
```

Replace `notes.example.com` with the real domain, then:

```bash
caddy validate --config /etc/caddy/Caddyfile
systemctl restart caddy
journalctl -u caddy -f
```

Wait for successful certificate issuance; the log must not show
`issuer:"local"`. Then:

1. Turn Cloudflare proxy to orange and set **SSL/TLS → Full (strict)**.
2. Turn **Rocket Loader off** (it breaks Svelte hydration).
3. Add a cache rule bypassing `/api/*` (the chat stream must never be cached).

Env for HTTPS mode:

```text
/etc/my-notes/api.env   CORS_ALLOWED_ORIGINS=https://notes.<domain>
                        COOKIE_SECURE=true
/etc/my-notes/web.env   ORIGIN=https://notes.<domain>
```

Restart the services after changing env files. `ORIGIN` must match the public
URL exactly, with no trailing slash.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Caddy welcome page | `cat /etc/caddy/Caddyfile` still has `file_server` or `root` |
| `502` | `curl http://127.0.0.1:3000/`; the frontend service may be down |
| `failed to install root certificate` | Site address is an IP; switch to `:80` or a real domain |
| Certificate warning in browser | Same cause, or the local CA was not trusted |
| Chat not realtime | `flush_interval -1` missing from the `reverse_proxy` block |
| Login succeeds then logs out | `COOKIE_SECURE=true` on HTTP, or `ORIGIN` mismatch |

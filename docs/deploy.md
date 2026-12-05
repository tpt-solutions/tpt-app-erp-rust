# Deploying the app

Written for: the operator who puts the static bundle and `erp-server` behind one origin.

The bundle is static files in `dist/`. Serve them from one origin, forward `/api/` to
`erp-server`, and send a Content-Security-Policy header. Spec sections 3.2, 6.5 and 12 set the
rules this follows.

## 1. Build the bundle

```bash
just wasm                              # trunk build --release, output in dist/
bash scripts/wasm-size.sh dist         # size gate against the baseline (spec 13)
bash scripts/csp-header.sh dist        # prints the CSP value for this build
```

Set `TPT_API_URL` at build time only if the API is on another origin. That needs CORS on the
server (framework ask A1). The default `/api` needs no build setting.

## 2. Content-Security-Policy

Trunk writes an inline module loader into `index.html`. Its hash changes with every build, so
the header must come from the same build that is deployed. The policy from
`scripts/csp-header.sh` is:

```
default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'sha256-<loader hash>'; connect-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'
```

Why each part is there:

- `script-src 'self' 'sha256-…'` allows only the loader Trunk writes, by hash. Without it the app
  does not start.
- `'wasm-unsafe-eval'` lets the browser compile the wasm module. Without it the module is refused.
  It does not allow `eval` of JavaScript.
- `connect-src 'self'` is the rule spec 6.5 names. It covers the API calls through `/api/`.

Spec 6.5 gave only `default-src 'self'; connect-src 'self'`. That alone blocks the loader and the
wasm module, so the spec's line is incomplete. Update spec 6.5 when this is accepted.

The hash must be regenerated for every release: run `scripts/csp-header.sh` on the `dist/` you
deploy, then update the header.

## 3. Reverse proxy (nginx example)

This is an example, not a tested production config. It serves `dist/` from one origin, forwards
`/api/` to `erp-server` on port 3000 with the prefix removed, and adds the CSP from step 2.
Replace the placeholders. TLS is terminated here (spec 12).

```nginx
server {
    listen 443 ssl http2;
    server_name erp.example.com;

    ssl_certificate     /etc/ssl/certs/erp.example.com.pem;
    ssl_certificate_key /etc/ssl/private/erp.example.com.key;

    root /srv/tpt-app-erp/dist;
    index index.html;

    # Same origin for the app and the API: the browser never makes a cross-origin call (spec 3.2).
    # The trailing slash on proxy_pass strips the /api/ prefix before forwarding.
    location /api/ {
        proxy_pass http://127.0.0.1:3000/;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }

    location / {
        try_files $uri /index.html;
        # Paste the output of: bash scripts/csp-header.sh dist
        add_header Content-Security-Policy "PASTE_CSP_HERE" always;
        add_header X-Content-Type-Options "nosniff" always;
        add_header Referrer-Policy "no-referrer" always;
    }
}

server {
    listen 80;
    server_name erp.example.com;
    return 301 https://$host$request_uri;
}
```

Notes:

- The CSP sits on the `/` location, which serves `index.html`. Hashed JS and wasm files under
  `/` get it too, which is harmless. Add the header to `/api/` only if the server does not already
  send one.
- `try_files` returns `index.html` for unknown paths so the in-app routes (for example
  `/gl/accounts/1`) load. The app reads its route from the URL.
- The proxy keeps no session. The token is held in browser memory only (spec 6.3), so there is no
  cookie to configure.

## 4. Checks before going live

- `curl -sI https://erp.example.com/ | grep -i content-security-policy` shows the header.
- Open the app in a browser with the developer tools console open. There must be no CSP violation.
- Sign in with a development token and load the chart of accounts. The request goes to `/api/`.

These checks are not yet recorded in `docs/manual-checks.md`. Record them when they are run.

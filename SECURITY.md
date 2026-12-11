# Security Policy

## Supported Versions

Security fixes are applied to the latest commit on `main` and the latest tagged release.

## Reporting a Vulnerability

Please **do not** report security vulnerabilities in public GitHub issues.

Instead, use GitHub's private vulnerability reporting for this repository:

- <https://github.com/neitomic/gist/security/advisories/new>

Include a clear description of the issue, reproduction steps (or a proof of concept), and any suggested mitigation. You can expect an initial response within a few days.

## Threat Model

`gist` is designed as a **single-user personal document inbox**, not a multi-tenant service:

- **Single shared secret**: The configured `GIST_TOKEN` grants read and write access to all documents, media, and comments. Treat it like a password and generate at least 24 random bytes (minimum enforced length is 16 characters).
- **Transport security**: `gist` serves plain HTTP and binds to `127.0.0.1:8787` by default. Never expose `gist` directly to the public internet without terminating TLS in front of it (for example via Caddy or nginx — see [`deploy/`](deploy/)).
- **Untrusted document content**: Uploaded HTML and inline SVG are sanitized server-side with `ammonia` and custom SVG attribute/reference filtering in the standard document view; scripts, inline event handlers, `<foreignObject>`, and external SVG references are stripped.
- **Sandboxed HTML mockup previews**: Original HTML previews (`/d/{project}/{slug}/preview`, used for `--raw` / `X-Gist-Html: raw` uploads or explicit `?view=preview`) are served under `Content-Security-Policy: sandbox allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox; frame-ancestors 'self'` (intentionally omitting `allow-same-origin` and `allow-top-navigation`) and embedded in a matching sandboxed `<iframe>`. Preview scripts run in a unique opaque origin (`null`) and cannot read `gist` cookies, `localStorage`, parent DOM, or authenticated APIs.
- **Content Security Policy**: Document pages enforce `script-src 'self' 'wasm-unsafe-eval'` with zero external script CDNs (Mermaid is self-hosted). Standalone SVG uploads and SVG media files are served under a sandboxed CSP.
- **Filesystem confinement**: Project names, slugs, and relative media paths are strictly validated and canonicalized to prevent path traversal outside `GIST_DATA`.
- **Login protection**: Browser sessions use a token-derived `HttpOnly`, `SameSite=Lax` cookie, logout is `POST`-only, redirect targets are validated against open redirects, and `/login` enforces per-client and global rate limits.

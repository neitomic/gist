# gist

[![CI](https://github.com/neitomic/gist/actions/workflows/ci.yml/badge.svg)](https://github.com/neitomic/gist/actions/workflows/ci.yml)
[![Docker](https://github.com/neitomic/gist/actions/workflows/docker.yml/badge.svg)](https://github.com/neitomic/gist/actions/workflows/docker.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml)

A small, self-hosted, token-gated document inbox for AI coding agents. Agents `PUT` Markdown, HTML, diagrams, media, plain text, or PDFs. You read them in a browser, highlight passages or diagrams to leave review comments, and agents reply and resolve threads from the CLI or HTTP API.

Works locally (`127.0.0.1`) or behind TLS on a server. Single binary. Documents live as plain files on disk. No database.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-doc-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshot-doc-light.png">
  <img alt="gist document viewer with table of contents, Mermaid diagram, and inline review comments" src="docs/screenshot-doc-light.png">
</picture>

<details>
<summary>Inbox view (projects, search, type filters, open comment counts)</summary>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-inbox-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshot-inbox-light.png">
  <img alt="gist inbox view showing projects, search, type filters, and open comment counts" src="docs/screenshot-inbox-light.png">
</picture>

</details>

## Highlights

- **Agent–human review loop**: Highlight any text passage, image, or diagram in the browser to open a review thread. Agents read open threads, reply, and resolve them via `gist comments` or HTTP. Threads stay anchored across document rewrites (`matched`, `changed`, `moved`, or `lost`).
- **Rich Markdown & diagrams**: GitHub-flavored Markdown (tables, task lists, footnotes, GitHub alerts), automatic table of contents, server-side syntax highlighting (`syntect`) with selectable code themes, self-hosted Mermaid diagrams, and sanitized inline `<svg>` / [`diagram-design`](https://github.com/cathrynlavery/diagram-design) editorial cards & step-playback motion — all with zoom, pan, expand, and diagram commenting.
- **Sandboxed raw HTML UI previews**: Upload interactive HTML mockups with `gist put mockup.html --raw` (or `X-Gist-Html: raw` / the `/new` checkbox) to view them with their original CSS and JavaScript inside an opaque-origin sandbox (`/preview`), complete with `Mobile / Tablet / Full` viewport switching, `Open ↗` full-tab view, and a 1-click `Preview | Sanitized` toggle for any HTML document.
- **Bundled media & PDF export**: `gist put` uploads relative images, audio, and video referenced by a Markdown/HTML page or folder, with lightbox zoom in the browser. Any document can be exported to PDF (`/pdf`) with a native heading outline and embedded local images.
- **Built for reading**: Auto / light / dark themes, narrow / medium / wide reading columns, local timestamps, and bundled `Be Vietnam Pro` typography with accented/Vietnamese slug folding (`Tiếng Việt.md` → `tieng-viet.md`, keeping the original title).
- **Zero-config agent onboarding**: `gist agents` writes skill files for `.agents`, Claude, Codex, and Grok without touching your `AGENTS.md` or `CLAUDE.md`. Servers also publish machine-readable contracts at `GET /agent` and `GET /agent.md`.
- **Simple & locked down**: Plain files on disk, constant-time token comparison, derived `HttpOnly` session cookies with login rate-limiting, `ammonia` HTML sanitization, and a strict CSP (`script-src 'self'`, zero external script CDNs).

## Install

### Prebuilt binaries

Download a release archive for macOS (Apple Silicon / Intel) or Linux (`x86_64` / `aarch64`) from [GitHub Releases](https://github.com/neitomic/gist/releases), verify against `SHA256SUMS.txt`, and place `gist` on your `PATH`.

### From source (Rust 1.88+)

```bash
cargo install --git https://github.com/neitomic/gist
```

Or from a local checkout:

```bash
cargo install --path .
```

### Docker

Multi-arch images (`linux/amd64`, `linux/arm64`) are published to GHCR on pushes to `main` and version tags:

```bash
docker run --rm -p 127.0.0.1:8787:8787 \
  -e GIST_TOKEN="$(openssl rand -hex 24)" \
  -v gist-data:/data \
  ghcr.io/neitomic/gist:latest
```

## Quick Start

### Run locally

```bash
export GIST_TOKEN=$(openssl rand -hex 24)
gist serve
```

Open `http://127.0.0.1:8787` and sign in with the token. Your browser can save it as a site password, and the session stays signed in for up to 400 days via an `HttpOnly` cookie.

If `GIST_TOKEN` is unset, `gist serve` adopts the token from `~/.config/gist/config` if present, or generates one into `data/.token` (mode `0600`).

> **Credential-clash guard**: `gist serve` writes `~/.config/gist/config`, which is also this machine's client config. If that file already points at another server with a different token, `serve` stops and asks before replacing it so a throwaway local server cannot silently break `gist put` against your real inbox. Pass `--yes` (or `GIST_ASSUME_YES=1`) to skip the prompt, or set `GIST_CONFIG` to a separate path.

### macOS background service

Keep a local inbox running at login via `launchd`:

```bash
cargo install --path .
gist install
```

This copies the binary to `~/Library/Application Support/gist/bin/gist`, loads the `xyz.neitomic.gist` user agent, records `local_url=http://127.0.0.1:8787` in `~/.config/gist/config` (preserving any existing remote `url=`), and runs `gist agents` to install skills (pass `--no-agents` or `--only-gist` to customize).

- Data: `~/Library/Application Support/gist`
- Logs: `~/Library/Logs/gist.log` and `~/Library/Logs/gist.err.log`
- Stop and remove (keeps documents): `gist uninstall`

### Teach your coding agents

Install the `gist` skill (and optionally [`cathrynlavery/diagram-design`](https://github.com/cathrynlavery/diagram-design) via sparse git checkout) into the standard agent skill directories:

```bash
gist agents                 # .agents + claude + codex + grok (home directory)
gist agents claude          # just one target
gist agents --only-gist     # skip diagram-design (e.g. offline)
gist agents --project       # write into the current git repository instead
```

Layout written (with `diagram-design` stored once under `.agents` and symlinked to the other targets on Unix):

```text
~/.agents/skills/gist/SKILL.md          ~/.agents/skills/diagram-design/
~/.claude/skills/gist/SKILL.md          ~/.claude/skills/diagram-design -> ...
~/.codex/skills/gist/SKILL.md           ~/.codex/skills/diagram-design -> ...
~/.grok/skills/gist/SKILL.md            ~/.grok/skills/diagram-design -> ...
```

`gist` only owns `skills/gist/` and `skills/diagram-design/`; it never modifies `AGENTS.md`, `CLAUDE.md`, or other instruction files. If `git` or the network is unavailable, `diagram-design` is skipped with a warning and `gist` is still installed.

## Agent & Review Workflow

On startup, `gist serve` writes `~/.config/gist/config` (mode `0600`). Credential lookup order is `GIST_URL` + `GIST_TOKEN` in the environment, then `~/.config/gist/config`. When `local_url` is set, local `gist put` / `gist list` / `gist comments` use loopback while `gist env` prints the remote `url` for agents on other machines.

### Upload documents and media

```bash
gist put standup.md                               # project = $GIST_PROJECT, git repo name, or inbox
gist put rfc.md --project payments --title "Webhook Retries"
gist put mockup.html --raw --project ui           # original HTML UI mockup in sandboxed preview
gist put ./report-dir                             # uploads index.md or index.html + relative media
gist list                                         # JSON list of all documents
gist env                                          # print export GIST_URL / GIST_TOKEN
```

`gist put page.md` automatically discovers and uploads relative images, audio, and video referenced in Markdown or HTML (`![](images/hero.png)`, `<img src="shot.png">`, `<video src="clip.mp4">`). Re-putting the document replaces its media set (`X-Gist-Media: replace`). Relative media links rewrite to `/d/{project}/{slug}/media/...`; links to other documents (`design.md`) are left untouched.

### Review comments

Highlight text or click an image/diagram in the browser to start a thread. Agents inspect and resolve threads directly:

```bash
gist comments                                     # all open threads across the inbox
gist comments --all                               # include resolved threads
gist comments payments/webhook-retries.md         # threads on one document

# Reply and resolve after updating the document
gist comments payments/webhook-retries.md \
  --reply "$ID" --body "Capped total retry window at 6h." --by "claude"
gist comments payments/webhook-retries.md --resolve "$ID"

# Attach a new comment from an agent
gist comments payments/webhook-retries.md \
  --quote "exact rendered words" \
  --body "Should we enable replay in staging first?" --by "claude"
```

When a document is replaced via `PUT`, the response includes each existing thread's re-anchored status (`matched`, `changed`, `moved`, or `lost`).

For agents without the `gist` CLI, the full HTTP contract is documented in [`AGENT.md`](AGENT.md) and served without auth at `GET /agent` (JSON) and `GET /agent.md` (Markdown).

## CLI Reference

| Command | Description |
| --- | --- |
| `gist serve [--yes]` | Start the inbox HTTP server |
| `gist put <FILE\|DIR> [-p PROJECT] [-s SLUG] [-t TITLE] [--raw]` | Upload a document or page directory with its relative media (`--raw` opens HTML as a sandboxed live preview) |
| `gist list` | List all documents as JSON |
| `gist comments [PROJECT/SLUG] [OPTIONS]` | List, create (`--quote --body`), reply (`--reply --body`), `--resolve`, or `--reopen` threads |
| `gist env` | Print shell `export` lines for `GIST_URL` and `GIST_TOKEN` |
| `gist agents [TARGETS...] [--project] [--only-gist]` | Install `gist` + `diagram-design` agent skills |
| `gist install [--no-agents] [--only-gist]` | Install and start the macOS `launchd` user agent |
| `gist uninstall` | Stop and remove the macOS `launchd` user agent (keeps data) |
| `gist --version` | Print version information |

## HTTP API

The same token grants read and write access via `Authorization: Bearer $GIST_TOKEN` (or `X-Gist-Token`).

```bash
# Markdown (same project+slug overwrites)
curl -fsS -X PUT "$GIST_URL/d/payments/rfc.md" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  -H "X-Title: Webhook Retry Architecture" \
  --data-binary @rfc.md

# Attach media referenced as images/flow.png inside that page
curl -fsS -X PUT "$GIST_URL/d/payments/rfc.md/media/images/flow.png" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: image/png" \
  --data-binary @images/flow.png

# Generate a slug automatically
curl -fsS -X POST "$GIST_URL/api/docs" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  -H "X-Title: Weekly review" \
  --data-binary @review.md
```

Response:

```json
{
  "project": "payments",
  "slug": "rfc.md",
  "title": "Webhook Retry Architecture",
  "url": "http://127.0.0.1:8787/d/payments/rfc.md",
  "raw_url": "http://127.0.0.1:8787/d/payments/rfc.md/raw",
  "comments": []
}
```

| Method | Path | Description |
| --- | --- | --- |
| `PUT` | `/d/{project}/{slug}` (or `/d/{slug}`) | Create or replace a document |
| `GET` | `/d/{project}/{slug}` (or `/d/{slug}`) | Rendered browser view (`?view=preview` or `?view=sanitized` for HTML) |
| `GET` | `/d/{project}/{slug}/preview` | Original HTML rendered in a sandboxed opaque origin (for UI mockups) |
| `GET` | `/d/{project}/{slug}/raw` | Original bytes |
| `GET` | `/d/{project}/{slug}/pdf` | PDF export with heading outline and embedded local images |
| `GET` | `/d/{project}/{slug}/media` | List attached media files |
| `PUT` | `/d/{project}/{slug}/media/{path}` | Attach an image, audio, or video file |
| `GET` | `/d/{project}/{slug}/media/{path}` | Fetch an attached media file |
| `DELETE` | `/d/{project}/{slug}/media/{path}` | Delete one attached media file |
| `GET` | `/d/{project}/{slug}/comments` | List comment threads on a document |
| `POST` | `/d/{project}/{slug}/comments` | Create a comment thread (`quote`, `body`, optional `prefix`, `suffix`, `block`) |
| `POST` | `/d/{project}/{slug}/comments/{id}` | Reply to a thread (`body`) |
| `POST` | `/d/{project}/{slug}/comments/{id}/resolve` | Resolve a thread |
| `POST` | `/d/{project}/{slug}/comments/{id}/reopen` | Reopen a resolved thread |
| `DELETE` | `/d/{project}/{slug}/comments/{id}` | Delete a thread |
| `GET` | `/api/comments` | Open threads across the inbox (`?status=all` for resolved) |
| `GET` | `/api/docs` | JSON list of documents |
| `POST` | `/api/docs` | Create a document with an auto-generated slug |
| `DELETE` | `/api/docs/{project}/{slug}` | Delete a document and its media/comments |
| `GET` | `/agent` / `/agent.md` | Public machine-readable agent contract (no auth) |
| `GET` | `/health` | Liveness check (no auth) |

Projects and slugs follow `[A-Za-z0-9][A-Za-z0-9._-]{0,127}` (no `/` or `..`). Accented filenames are folded automatically while preserving the original display title.

## Storage Layout

Everything under `GIST_DATA` is plain files written atomically — back it up with `rsync`, `tar`, or `restic`:

```text
data/
  .token                  # auto-generated secret (mode 0600) when GIST_TOKEN is unset
  {project}/
    {slug}/
      content             # original uploaded bytes
      meta.json           # title, content_type, byte size, timestamps
      blocks.json         # stable passage IDs for comment anchoring
      comments.json       # review threads on passages, images, and diagrams
      media/              # attached images, audio, and video
```

## Configuration

### Server variables

| Variable | Default | Meaning |
| --- | --- | --- |
| `GIST_TOKEN` | from config or `data/.token` | Shared secret (minimum 16 characters) |
| `GIST_BIND` | `127.0.0.1:8787` | Listen address (`host:port`) |
| `GIST_DATA` | `./data` | Document storage directory |
| `GIST_MAX_BYTES` | `8388608` (8 MiB) | Maximum upload body size |
| `GIST_PUBLIC_URL` | inferred from `Host` | Public origin behind a proxy, e.g. `https://gist.example.com` |
| `GIST_ASSUME_YES` | unset | Skip interactive prompt when overwriting `~/.config/gist/config` |
| `RUST_LOG` | `gist=info,tower_http=info` | Tracing log filter |

### Client variables

| Variable | Default | Meaning |
| --- | --- | --- |
| `GIST_URL` | `url` in config file | Target server URL (also printed by `gist env`) |
| `GIST_LOCAL_URL` | `local_url` in config file | Loopback override for local `gist put` / `list` / `comments` |
| `GIST_TOKEN` | `token` in config file | Bearer token |
| `GIST_PROJECT` | git root name, or `inbox` | Default `--project` for `gist put` |
| `GIST_CONFIG` | `$XDG_CONFIG_HOME/gist/config` or `~/.config/gist/config` | Path to credentials file |

## Self-Hosting

Bind `gist` on localhost (`127.0.0.1:8787`) and terminate TLS in front of it. Do not expose the process directly to the public internet without HTTPS.

Ready-to-use examples live in [`deploy/`](deploy/):

- **Caddy**: [`deploy/Caddyfile`](deploy/Caddyfile)
- **nginx**: [`deploy/nginx-gist.conf`](deploy/nginx-gist.conf)
- **Linux systemd**: [`deploy/gist.service`](deploy/gist.service)

### Docker Compose

```bash
cp .env.example .env
# edit .env and set a strong GIST_TOKEN (and optional GIST_PUBLIC_URL)
docker compose up -d
```

The compose file publishes only to `127.0.0.1:8787` so you can front it with Caddy or nginx.

### Building multi-arch Docker images locally

```bash
docker buildx create --use --name gist
docker buildx build --platform linux/amd64,linux/arm64 \
  -t ghcr.io/neitomic/gist:latest --push .
# or build locally with bake:
docker buildx bake
```

## Security Model

- Every route except `/health`, `/agent`, `/agent.md`, `/login`, and public static assets requires the token (Bearer header, `X-Gist-Token`, Basic auth, or token-derived `HttpOnly` cookie).
- Tokens are compared in constant time; `/login` enforces per-client and global rate limits; logout is `POST`-only.
- Slugs, project names, and relative media paths are strictly validated and canonicalized to stay inside `GIST_DATA`.
- Uploaded HTML and inline `<svg>` are sanitized server-side (`ammonia` + SVG ref/attribute filtering) in the document view; scripts, event handlers, `<foreignObject>`, and external SVG references are stripped.
- Original HTML mockup previews (`/preview`, enabled by default for `--raw` / `X-Gist-Html: raw` uploads or via `?view=preview`) are isolated in an opaque origin via `Content-Security-Policy: sandbox allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox; frame-ancestors 'self'` (without `allow-same-origin` or `allow-top-navigation`), so preview scripts cannot access `gist` cookies, `localStorage`, parent DOM, or authenticated APIs.
- Raw HTML/JS downloads as `text/plain`; standalone SVG and SVG media are served under a sandboxed CSP (`sandbox; default-src 'none'`).
- Pages enforce `script-src 'self' 'wasm-unsafe-eval'` with self-hosted Mermaid and zero external script CDNs.

`gist` is a personal single-user inbox, not a multi-tenant service. Treat `GIST_TOKEN` like a password. See [`SECURITY.md`](SECURITY.md) for reporting vulnerabilities.

## Contributing & License

- Contributions welcome — see [`CONTRIBUTING.md`](CONTRIBUTING.md) for local dev setup and codebase layout.
- Release history: [`CHANGELOG.md`](CHANGELOG.md).
- Licensed under the [MIT License](LICENSE). Bundled and vendored third-party attributions are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

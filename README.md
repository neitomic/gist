# gist

A small token-gated drop box. Agents `PUT` markdown, HTML, text, images, or PDFs. You read them in a browser.

Works on a laptop (`127.0.0.1`) or behind TLS on a server. Documents live as files. No database.

## Run locally

```bash
export GIST_TOKEN=$(openssl rand -hex 24)
cargo run --release -- serve
```

Open http://127.0.0.1:8787 and sign in with the token. The browser can save it as a site password. After that it stays signed in for up to 400 days via a cookie.

If `GIST_TOKEN` is unset, a token is generated and written to `data/.token` (mode `0600`).

`gist serve` rewrites `~/.config/gist/config`, which is also this machine's client
credentials. If that file already points at another server with a different token,
serving stops and asks first, so a throwaway server cannot silently break `gist put`
against your real inbox. `--yes` (or `GIST_ASSUME_YES=1`) skips the question; with no
terminal to ask, it refuses rather than overwriting. Normally there is nothing to ask:
`serve` adopts the token already in the file.

## Agents

The server writes `~/.config/gist/config` (mode `0600`) on startup. Local agents should never log in through the browser.

```bash
# after the server has been started once
gist put standup.md                    # project = git repo name, or inbox
gist put standup.md --project gist
gist put report.html --title "Q3"
gist list
gist env          # print export GIST_URL / GIST_TOKEN for a remote agent
```

Teach a coding agent to use the inbox (installs both the `gist` skill and [`cathrynlavery/diagram-design`](https://github.com/cathrynlavery/diagram-design) via sparse git checkout):

```bash
gist agents                 # agents + claude + codex + grok, for this machine
gist agents claude          # just one
gist agents --only-gist     # skip diagram-design (e.g. offline)
gist agents --project       # write into this repository instead
```

The shared `.agents` skill folder plus Claude, Codex and Grok all read skills from the same layout, so each gets `skills/gist/SKILL.md` and `skills/diagram-design/` (stored once under `.agents` and symlinked to the other targets on Unix):

```
~/.agents/skills/gist/SKILL.md          ~/.agents/skills/diagram-design/
~/.claude/skills/gist/SKILL.md          ~/.claude/skills/diagram-design -> ...
~/.codex/skills/gist/SKILL.md           ~/.codex/skills/diagram-design -> ...
~/.grok/skills/gist/SKILL.md            ~/.grok/skills/diagram-design -> ...
```

`--project` writes the same paths at the top of the current repository, wherever
in the tree you run it. gist only ever owns `skills/gist/` and `skills/diagram-design/`; it does not touch
`AGENTS.md`, `CLAUDE.md`, or anything else you wrote. Re-running overwrites just those
skill folders. If `git` or the network is unavailable, `diagram-design` is skipped with a warning and `gist` is still installed.

Credential order: `GIST_URL` + `GIST_TOKEN` in the environment, then `~/.config/gist/config`. If the file has `local_url`, this machine's `gist put` / `gist list` use that; `gist env` prints `url` for a remote agent.

Public contract (no token in the response):

- `GET /agent` — JSON
- `GET /agent.md` — this protocol

If the `gist` binary is not on `PATH`, agents `PUT $GIST_URL/d/{slug}` with `Authorization: Bearer $GIST_TOKEN`. Full contract: [AGENT.md](AGENT.md).

Install the binary somewhere on `PATH`:

```bash
cargo install --path .
```

### macOS service

Keep a local inbox running in the background (launchd user agent, login + keep-alive):

```bash
cargo install --path .
gist install
```

That copies the binary into `~/Library/Application Support/gist/bin/gist`, loads `xyz.neitomic.gist`, writes `local_url=http://127.0.0.1:8787` into `~/.config/gist/config`, and runs `gist agents` to install the `gist` + `diagram-design` skills (pass `--no-agents` or `--only-gist` to customize). `gist put` and `gist list` on this machine use that loopback URL. A remote `url=` already in the file is left alone; `gist env` still prints it for agents on other machines.

```bash
gist uninstall    # stop launchd, keep documents
```

Data: `~/Library/Application Support/gist`. Logs: `~/Library/Logs/gist.log`. Bind: `127.0.0.1:8787` (`GIST_BIND` / `GIST_DATA` / `GIST_TOKEN` work as usual).

## Agent API

Same token for write and read. Send it as `Authorization: Bearer …` (or `X-Gist-Token`).

```bash
# Markdown (rendered in the inbox)
curl -fsS -X PUT "$GIST_URL/d/standup.md" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  --data-binary @standup.md

# HTML (sanitized before display)
curl -fsS -X PUT "$GIST_URL/d/report.html" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/html" \
  --data-binary @report.html

# Image used by that page (`<img src="shot.png">` or `![](shot.png)`)
curl -fsS -X PUT "$GIST_URL/d/inbox/report.html/media/shot.png" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: image/png" \
  --data-binary @shot.png

# Plain text / JSON / anything else
curl -fsS -X PUT "$GIST_URL/d/trace.json" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: application/json" \
  --data-binary @trace.json

# Optional title; omit the slug and one is generated
curl -fsS -X POST "$GIST_URL/api/docs" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  -H "X-Title: Weekly review" \
  --data-binary @review.md
```

`PUT` to the same slug overwrites. Response:

```json
{
  "slug": "standup.md",
  "title": "Standup",
  "url": "http://127.0.0.1:8787/d/standup.md",
  "raw_url": "http://127.0.0.1:8787/d/standup.md/raw"
}
```

| Method | Path | What |
| --- | --- | --- |
| `PUT` | `/d/{slug}` | Create or replace a document |
| `GET` | `/d/{slug}` | Rendered view (browser) |
| `GET` | `/d/{slug}/raw` | Original bytes |
| `GET` | `/d/{slug}/pdf` | PDF of the document (headings become the outline) |
| `PUT` | `/d/{project}/{slug}/media/{path}` | Attach an image, audio, or video file |
| `GET` | `/d/{project}/{slug}/media/{path}` | Fetch that file |
| `GET` | `/d/{project}/{slug}/comments` | Threads on passages in that document |
| `POST` | `/d/{project}/{slug}/comments` | Add a thread (`quote`, `body`, optional `prefix`, `suffix`, `block`) |
| `POST` | `/d/{project}/{slug}/comments/{id}` | Reply (`body`) |
| `POST` | `/d/{project}/{slug}/comments/{id}/resolve` | Resolve a thread |
| `GET` | `/api/comments` | Open threads across the inbox |
| `DELETE` | `/api/docs/{slug}` | Remove |
| `GET` | `/api/docs` | JSON list |
| `GET` | `/health` | Liveness, no auth |

`gist put notes.md` uploads a markdown or HTML page and any images, audio, or video it references with a relative path, such as `![](images/hero.png)`. `gist put ./directory` does the same for a folder that contains `index.html` or `index.md`. Putting the page again with the CLI replaces that media set. `X-Gist-Media: replace` does the same on a raw PUT.

Relative media URLs in the rendered page point at `/d/{project}/{slug}/media/...`. A link to another document (`design.md`) is left alone. Uploaded HTML is still sanitized: scripts and stylesheets from the document do not run. SVG is served as an image. PDF export embeds those local images and does not read paths outside the document's media directory.

Slugs are `[A-Za-z0-9][A-Za-z0-9._-]{0,127}`. No paths, no `..`. A Vietnamese (or other accented) name is folded into that charset instead of rejected: `Tiếng Việt.md` is stored as `tieng-viet.md`, and the original title is kept.

Markdown is converted to HTML with GitHub-flavored extras (tables, task lists, footnotes, alerts), a table of contents, and server-side syntax highlighting (theme picker on the doc page). The header has an appearance control (auto / light / dark) and a reading-font control (English / Tiếng Việt), both stored in the browser. Fenced `mermaid` blocks render in the browser. Uploaded HTML is passed through [ammonia](https://docs.rs/ammonia) so scripts and event handlers from the document do not run. Raw HTML/JS is served as `text/plain`. Images, audio, and video attached to a page are served with their own type.

## Environment

| Variable | Default | Meaning |
| --- | --- | --- |
| `GIST_TOKEN` | generated into `data/.token` | Shared secret, min 16 chars |
| `GIST_BIND` | `127.0.0.1:8787` | Listen address |
| `GIST_DATA` | `./data` | Document directory |
| `GIST_MAX_BYTES` | `8388608` (8 MiB) | Upload cap |
| `GIST_PUBLIC_URL` | inferred from `Host` | Public origin, e.g. `https://gist.example.com` |

## Run on a server

Bind on localhost and terminate TLS in Caddy or nginx. Do not expose the process on the public internet without HTTPS.

```bash
export GIST_TOKEN=…          # long random value
export GIST_BIND=127.0.0.1:8787
export GIST_DATA=/var/lib/gist
export GIST_PUBLIC_URL=https://gist.example.com
```

Caddy:

```caddyfile
gist.example.com {
    reverse_proxy 127.0.0.1:8787
}
```

Docker (this machine):

```bash
docker build -t gist .
docker run --rm -p 127.0.0.1:8787:8787 \
  -e GIST_TOKEN="$GIST_TOKEN" \
  -e GIST_BIND=0.0.0.0:8787 \
  -v gist-data:/data \
  gist
```

linux/amd64 and linux/arm64 (buildx). A multi-arch image has to be pushed to a registry; `--load` only works for one platform:

```bash
docker buildx create --use --name gist
docker buildx build --platform linux/amd64,linux/arm64 \
  -t ghcr.io/neitomic/gist:latest --push .
# or without pushing: docker buildx bake
```

Pushes to `main` publish `ghcr.io/neitomic/gist` for both architectures.

Inside the container the process listens on all interfaces; keep the published port on `127.0.0.1` or behind a proxy.

## Security model

- Every read and write except `/health` needs the token (header, `X-Gist-Token`, or HttpOnly cookie after login).
- Tokens are compared in constant time.
- Body size is capped.
- Slugs cannot escape the data directory.
- HTML is sanitized. User documents cannot run script.
- Every page loads `/static/theme.js` for the appearance picker. The document viewer also loads `/static/doc.js` (code-theme picker, copy buttons, TOC highlighting, zoom/comments, and the built-in `diagram-design` motion controller) and self-hosted `/static/mermaid.min.js` when Mermaid blocks are present. CSP enforces `script-src 'self'` with no external script CDNs.

This is a personal inbox, not a multi-user product. Treat the token like a password.

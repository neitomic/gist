# Contributing to gist

Contributions are welcome — bug fixes, rendering improvements, tests, and documentation updates alike.

## Prerequisites

- Rust **1.88+** (matches `rust-version` in [`Cargo.toml`](Cargo.toml))
- `git` (optional, used by `gist agents` when installing `diagram-design`)

## Local Development

Clone the repository and run the test suite:

```bash
git clone https://github.com/neitomic/gist.git
cd gist
cargo test --locked
```

### Running a Dev Server Safely

`gist serve` writes credentials to `~/.config/gist/config` by default. If you already use `gist` for your personal inbox, point `GIST_CONFIG` and `GIST_DATA` at a temporary directory when developing so you never clobber your real credentials:

```bash
GIST_CONFIG=/tmp/gist-dev/config \
GIST_DATA=/tmp/gist-dev/data \
GIST_BIND=127.0.0.1:8788 \
cargo run -- serve
```

Then point CLI commands at the dev instance:

```bash
GIST_CONFIG=/tmp/gist-dev/config cargo run -- put README.md --project dev
GIST_CONFIG=/tmp/gist-dev/config cargo run -- list
```

## Codebase Map

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | HTTP router, Axum handlers, CSP/security headers, login rate-limiting, integration tests |
| `src/cli.rs` | CLI parsing (`serve`, `put`, `list`, `comments`, `env`, `agents`, `install`, `uninstall`) |
| `src/store.rs` | Filesystem document & media storage, per-document locking, slug normalization |
| `src/render.rs` | Markdown rendering (`pulldown-cmark`), HTML/SVG sanitization (`ammonia`), TOC, `diagram-design` wrappers |
| `src/blocks.rs` | Passage extraction and stable block alignment across document rewrites |
| `src/comments.rs` | Review comment threads, replies, resolution, and anchor status (`matched`/`changed`/`moved`/`lost`) |
| `src/media.rs` | Relative media discovery (`gist put` for files and page directories) and path normalization |
| `src/pdf.rs` | PDF export via vendored `markdown2pdf` with heading outlines and confined local image loading |
| `src/pages.rs` | Server-rendered HTML templates and CSS (inbox, document viewer, login, upload) |
| `src/highlight.rs` | Server-side syntax highlighting (`syntect`) and code color themes |
| `src/auth.rs` | Constant-time token checks, Bearer/Basic/`X-Gist-Token` parsing, derived session cookies |
| `src/config.rs` | `~/.config/gist/config` loading, merging, and credential-clash protection |
| `src/agents.rs` | `gist agents` skill installation for `.agents`, Claude, Codex, and Grok |
| `src/service.rs` | macOS `launchd` user agent installation and removal |
| `src/agent_skill.md` | Embedded `SKILL.md` body installed by `gist agents` |
| `static/` | Client JS (`theme.js`, `doc.js`, self-hosted `mermaid.min.js`) and `Be Vietnam Pro` fonts |
| `vendor/markdown2pdf/` | Vendored PDF transpiler with page-break layout patches (see `vendor/markdown2pdf/GIST.md`) |

## Before Opening a Pull Request

Run the same checks that CI runs:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

A few conventions to keep in mind:

- **Keep contracts in sync**: If you change HTTP routes, headers, or CLI flags, update [`AGENT.md`](AGENT.md), [`src/agent_skill.md`](src/agent_skill.md), the `/agent` JSON handler in `src/main.rs`, and [`README.md`](README.md).
- **Preserve the security invariants**: No external script CDNs, no bypassing `ammonia` / SVG sanitization, and no filesystem paths that can escape `GIST_DATA`.
- **Add tests**: Most modules have unit tests right beside the implementation, and end-to-end HTTP tests live in `src/main.rs`.
- **Keep PRs focused**: One clear change per PR makes review fast and git history easy to read.

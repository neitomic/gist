# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Token-gated document inbox**: Self-hosted Rust/Axum server with filesystem-only storage (no database), constant-time token verification, derived `HttpOnly` session cookies, login rate-limiting, and strict CSP (`script-src 'self'`).
- **Rich Markdown & HTML viewer**: GitHub-flavored Markdown (tables, task lists, footnotes, GitHub alerts), automatic table of contents, server-side syntax highlighting (`syntect`) with selectable code themes, auto/light/dark appearance toggle, narrow/medium/wide reading column control, and bundled `Be Vietnam Pro` font with accented/Vietnamese slug folding.
- **Sandboxed raw HTML UI previews**: Upload original HTML mockups via `gist put --raw`, `X-Gist-Html: raw`, or the `/new` upload checkbox to view them with intact CSS, JavaScript, and inlined local media inside an opaque-origin sandboxed preview (`/d/{project}/{slug}/preview`) with `Preview | Sanitized` toggle, `Mobile / Tablet / Full` viewport switcher, and full-tab `Open` link.
- **Diagrams & motion playback**: Self-hosted Mermaid rendering (`v11.17.2`) and sanitized inline `<svg>` support with per-block ID namespacing, zoom/pan/expand controls, and built-in `diagram-design` editorial cards and step-playback motion controller.
- **Bundled media & lightbox**: Automatic upload of relative images, audio, and video via `gist put` (single file or directory with `index.md` / `index.html`), lightbox image zoom, and sandboxed CSP for SVG media and standalone SVG previews.
- **PDF export**: `/d/{project}/{slug}/pdf` renders documents to PDF with native heading outlines, embedded local images, and improved table/code page-break handling via vendored `markdown2pdf`.
- **Passage, image & diagram review comments**: Highlight text or select images/diagrams in the browser to start review threads; agents read, reply, resolve, and reopen threads via `gist comments` or HTTP API, with automatic passage re-anchoring (`matched`, `changed`, `moved`, `lost`) across document rewrites.
- **Coding agent integration**: Public `/agent` (JSON) and `/agent.md` contracts, plus `gist agents` to install the `gist` and `diagram-design` skills for `.agents`, Claude, Codex, and Grok.
- **CLI & operations**: `gist` CLI (`serve`, `put`, `list`, `comments`, `env`, `agents`, `install`, `uninstall`, `--version`), credential-clash guard, graceful `SIGINT`/`SIGTERM` shutdown, macOS `launchd` user service (`gist install`), multi-arch (`linux/amd64`, `linux/arm64`) Docker images on GHCR, and deployment examples for Caddy, nginx, and systemd.
- **Open-source documentation & automation**: MIT `LICENSE`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `SECURITY.md`, `.env.example`, GitHub Actions CI (Linux + macOS), tag-based GitHub Release binary builds, Dependabot, and issue/PR templates.

### Fixed

- Classify standalone `.svg` uploads (`image/svg+xml`) as `Kind::Image` so they render inline previews and display the `IMG` badge instead of falling back to plain text.


# Third-Party Notices

`gist` is licensed under the [MIT License](LICENSE). It bundles or vendors the following third-party works, each of which remains under its own license:

## Bundled Frontend Assets

- **Mermaid** (`static/mermaid.min.js`, v11.17.2)
  - License: MIT License
  - Source: <https://github.com/mermaid-js/mermaid>
- **Be Vietnam Pro** (`static/fonts/bevietnampro-*.woff2`)
  - License: SIL Open Font License 1.1 — full text in [`static/fonts/OFL.txt`](static/fonts/OFL.txt)
  - Copyright 2021 The Be Vietnam Pro Project Authors (<https://github.com/bettergui/BeVietnamPro>)

## Vendored Crates

- **markdown2pdf** (`vendor/markdown2pdf/`, v1.6.0)
  - License: MIT License — full text in [`vendor/markdown2pdf/LICENSE`](vendor/markdown2pdf/LICENSE)
  - Copyright (c) 2023 Ismael Shakverdiev (<https://github.com/theiskaa/markdown2pdf>)
  - Local modifications for page-break handling and bottom margins are summarized in [`vendor/markdown2pdf/GIST.md`](vendor/markdown2pdf/GIST.md).
- **STIX Two Math** (`vendor/markdown2pdf/assets/fonts/STIXTwoMath.otf`)
  - License: SIL Open Font License 1.1 — full text in [`vendor/markdown2pdf/assets/fonts/OFL.txt`](vendor/markdown2pdf/assets/fonts/OFL.txt)

## Optional Runtime Skill

- **diagram-design** (<https://github.com/cathrynlavery/diagram-design>)
  - Not vendored in this repository. When running `gist agents` (or `gist install` without `--only-gist` / `--no-agents`), `gist` optionally fetches `skills/diagram-design` via a sparse `git` checkout so coding agents can author inline SVG diagrams natively.

## Rust Crate Dependencies

Direct and transitive Rust dependencies are declared in [`Cargo.toml`](Cargo.toml) and pinned in [`Cargo.lock`](Cargo.lock).

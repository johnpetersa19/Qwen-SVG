# Qwen-SVG

Local Rust tool (CLI + MCP server) to create, edit, render, and validate multimodal **Qwen-SVG** documents without consuming image-model API tokens.

Based on the **Qwen-SVG** specification (`arXiv:2612.15631`), which unifies vision, language, and audio in an explicit, editable SVG code representation.

## Modalities

- **`CodeImage`**: vector shapes (`<path>`, primitives), gradients, layers (`data-qwen-layer`), and groups (`<g>`).
- **`CodeVideo`**: SMIL animations and CSS `@keyframes` with timeline and metadata (runtime/MP4 export in development).
- **`CodeLanguage`**: multilingual text (`<text>`) and glyph/calligraphy paths (layout/calligraphy in development).
- **`CodeAudio`**: windowed `<cosine>` (C-DCT/MDCT, `q9` profile) and `<band>` representation with an embedded Web Audio decoder.
- **`MultiModal`**: multiple documents combined inside a single `<svg>`.

## Workspace

| Crate | Description |
|---|---|
| `qwen-svg-core` | Multimodal types, modular SVG parser/serializer, semantic validation, AST editing, boolean ops (`flo_curves`), path simplification (`geo`), PNG rendering (`resvg`), and TypeScript bindings (`ts-rs`). |
| `qwen-svg-cli` | `qwen-svg` binary with `create`, `edit`, `validate`, `render`, `extract`, `compose`, `diff`, `mcp`, and `completions` subcommands. |
| `qwen-svg-mcp` | `stdio` MCP server (`rmcp`) with `--root` sandboxing for relative paths and protection against path traversal and symlink escapes. |
| `qwen-svg-gtk` | GTK4 / libadwaita desktop app skeleton (isolated from the main CI job). |

## Quick Start

### Build

```bash
# Build without GTK4 dependencies
cargo build -p qwen-svg-core -p qwen-svg-cli -p qwen-svg-mcp

# Full workspace (requires libgtk-4-dev, libadwaita-1-dev, gettext)
cargo build --workspace
```

### CLI

```bash
# General help
cargo run -p qwen-svg-cli -- --help

# Create and validate a document
cargo run -p qwen-svg-cli -- create image --output output.svg --width 640 --height 480
cargo run -p qwen-svg-cli -- validate output.svg --strict

# Edit using JSON operations (same contract as MCP)
cargo run -p qwen-svg-cli -- edit output.svg --output edited.svg \
  --ops-json '[{"type":"add_path","layer_id":"layer-1","path_data":"M 20 20 L 200 20 L 200 120 Z","style":null}]'

# Render to PNG
cargo run -p qwen-svg-cli -- render edited.svg --output edited.png --format png --background ffffff

# Start the MCP server over stdio with a sandbox root
cargo run -p qwen-svg-cli -- mcp --transport stdio --root ./work
```

## MCP Server

Tools currently exposed over `stdio`:

| Tool | Purpose |
|---|---|
| `create_svg` | Create a Qwen-SVG document (`image`, `video`, `text`, `audio`, `multimodal`). |
| `validate_svg` | Parse and semantically validate a document (optional `strict` mode). |
| `edit_svg` | Apply a batch of `EditOperation` items (returns `applied`, `total`, `createdIds`, and `failures`). |
| `render_svg` | Render a document to PNG, MP4, WebM, GIF, WAV, or MP3 (with optional scale/size, background, `fps`, `codec`, `crf`). |
| `extract_svg` | Extract components (`paths`, `gradients`, `text`, `animations`, `audio`, `fonts`, `layers`, or `all`) to JSON files inside the sandbox. |

When `--root <dir>` is set, all paths are resolved relative to the root with canonicalization of existing ancestors, blocking `..` escapes, absolute paths, and symlink escapes.

## Verification

```bash
# Format, lint, and tests (core, cli, mcp) — matches CI
cargo fmt --all -- --check
cargo clippy -p qwen-svg-core -p qwen-svg-cli -p qwen-svg-mcp --all-targets -- -D warnings
cargo test -p qwen-svg-core -p qwen-svg-cli -p qwen-svg-mcp

# GTK4 crate check
cargo check -p qwen-svg-gtk
cargo clippy -p qwen-svg-gtk --all-targets -- -D warnings
```

## Current Status

- **Completed and validated (Phases 1–6 core + 8 diff + all 17 `EditOperation` variants):** multimodal types, parser/serializer (including `<audio rate>`, `<g gainDb>`, and RLE `bins`), semantic validation, `diff` (CLI + `core::diff`), `create`/`validate`/`edit` (AST + `flo_curves` boolean ops + `geo` simplification + `add_text` + `add_animation` + `MultiModal` editing), `extract` (CLI + MCP `extract_svg`), `compose` (`overlay`, `sequence`, `grid`, `timeline`), `render` (PNG via `resvg`; MP4/WebM/GIF via system `ffmpeg` pipe + `CodeVideo` runtime; WAV PCM 16-bit via pure-Rust C-DCT/MDCT synthesis + MP3 via `ffmpeg`; forward MDCT `CodeAudio` encoder with 11 fixed noise bands), `core::text` (horizontal/vertical/sideways line layout, calligraphy `ink`/`median` glyph groups, and glyph control-point editing), `stdio` MCP server with 5 tools + hardened sandbox, and **169 passing tests**.
- **Partial:** `CodeLanguage` (direct `.ttf`/`.otf` outline extraction via `ttf-parser` pending) and MCP (HTTP/SSE transport pending).
- **Pending:** WASM audio decoder, `watch`/`batch` CLI modes, release packaging, and GTK4 app integration.

## License

GPL-3.0-or-later — see [COPYING](COPYING).

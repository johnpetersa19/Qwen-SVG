# Roteiro: Qwen-SVG CLI Tool (Rust)
**Ferramenta de linha de comando em Rust para IAs editarem/criarem SVG multimodal localmente**

---

## 🎯 Objetivo
Criar uma CLI em **Rust** (integrada ao projeto GTK4 existente) que permita a IAs manipular arquivos Qwen-SVG (CodeImage, CodeVideo, CodeLanguage, CodeAudio) **localmente**, sem consumir tokens de API.

---

## ✅ Auditoria — 18/12/2026 (v4.0)

### Resumo do estado real
| Métrica | Valor |
|---------|-------|
| Crates no workspace | 4 (`qwen-svg-core`, `qwen-svg-cli`, `qwen-svg-mcp`, `qwen-svg-gtk`) |
| Arquivos Rust | 44 |
| Linhas de código Rust | 9 454 |
| Maior arquivo | `crates/qwen-svg-core/src/edit.rs` (956 linhas) — contrato de edição + `apply_operations` |
| Bindings TypeScript | 84 arquivos `.ts` em `crates/qwen-svg-core/bindings/` |
| Testes totais | 136 (107 unit + 18 integration + 4 MCP + 6 CLI e2e + 1 stdio e2e) |
| `cargo fmt --check` | ✅ passa |
| `cargo check --workspace --all-targets` | ✅ passa |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ passa |
| `cargo test --workspace --all-targets` | ✅ 136 passed |
| CI | ✅ `.github/workflows/ci.yml` (jobs core/cli/mcp e GTK4 separados) |
| Último commit | `190dd49` (branch `rust-cli`) |

### O que **já está implementado** (Fase 1 completa + Fase 2 bugs corrigidos + parte da Fase 6)

#### qwen-svg-core
- ✅ Tipos multimodais completos: `CodeImage`, `CodeVideo`, `CodeLanguage`, `CodeAudio`, `QwenSvgDocument` (enum com 5 variantes)
- ✅ Elementos SVG: `Path`, `Rect`, `Circle`, `Ellipse`, `Polygon`, `Polyline`, `Line`, `Group`, `Text`, `TSpan`, `TextPath`, `Use`, `Image`
- ✅ Path data estruturado: `PathCommand` (M, L, H, V, C, S, Q, T, A, Z) + parser/serializer robusto (coordenadas implícitas, flags compactas de arco, expoentes válidos)
- ✅ Gradientes (linear/radial), `Defs`, `Layer`, `Style`, `Paint`, `Color`, `Transform`, `ViewBox`
- ✅ `Defs` completo com 6 coleções: `linear_gradients`, `radial_gradients`, `clip_paths`, `masks`, `filters`, `patterns` — **todas com parse e serialize**
- ✅ `BlendMode` serializado em kebab-case SVG (`color-dodge`, `color-burn`, `hard-light`, `soft-light`)
- ✅ Metadados por modalidade + `ElementId` tipado (geração lazy no parser)
- ✅ Metadados completos de imagem/vídeo/linguagem/áudio (title, description, creator, created, modified, artist, duration, channels, bit_depth, primary_language, languages, has_calligraphy)
- ✅ `CodeVideo` (animations, keyframes, timeline, metadata), `CodeLanguage` (text_elements, glyph_paths, font_faces, metadata) e `CodeAudio` (metadata, script) preservados no round-trip
- ✅ Parser SVG → AST (`parse_qwen_svg`) usando `roxmltree` 0.21 (atualizado na Pré-Fase 3)
- ✅ Serializer AST → SVG (`document_to_svg`) usando `quick-xml` 0.31
- ✅ **Pré-Fase 3 concluída**: `svg_parser.rs` (3 768 linhas) dividido em `parser/` (9 módulos: mod, lengths, defs, transform, style, elements, text, audio, paths) e `serializer/` (7 módulos: mod, common, defs, video, language, audio, multimodal) + `impls.rs`, com API pública preservada
- ✅ **Contrato de edição unificado** (`core/src/edit.rs`): `EditOperation` + `StyleParams`/`PaintParams`/`TransformParams`/`AnimationParams`/`TextParams`/`CosineWindowParams`/`BandWindowParams` com serde + JsonSchema + TS — CLI (`--ops-json`/`--ops-file`) e MCP (`edit_svg`) compartilham o mesmo tipo
- ✅ **Render PNG real** (`core/src/render.rs`): `render_png`/`render_svg_png` via `resvg` 0.51 (re-exports `resvg::usvg`/`resvg::tiny_skia`), `RenderOptions` (scale/width/height/background), `RenderError` tipado
- ✅ **`apply_operations` real** (`core/src/edit.rs`): `EditOutcome {applied, failures[{index, operation, message}], created_ids}` — falhas por operação sem abortar o lote; busca recursiva em grupos; 13 operações de AST + janelas de áudio
- ✅ **Boolean ops + simplify** (`core/src/geometry.rs`): `boolean_op` (union/difference/intersection via `flo_curves` curve-exact, com `catch_unwind` p/ inputs degenerados) e `simplify_path` (Douglas-Peucker via `geo::Simplify` + refit cúbico via `fit_curve_loop`); conversão completa PathData↔flo_curves (quadratic→cubic, arc→cubics kappa, smooth refletido)
- ✅ Marcadores de modalidade (`data-qwen-code-*`) preservados no round-trip
- ✅ **Layers marcadas** (`data-qwen-layer="true"`) com name/locked/visible preservados; layers invisíveis (`display="none"`) preservadas, com precedência style > atributo
- ✅ Criação normalizada de documentos (`create_document`, `CreateDocumentOptions`, `DocumentKind`)
- ✅ Suporte a multimodal (vários documentos dentro de um `<svg>` wrapper)
- ✅ Exportação TypeScript via `ts-rs` (72 arquivos `.ts` em `bindings/`)
- ✅ JSON Schema via `schemars` para MCP
- ✅ **Validação semântica centralizada** (`validation.rs`: `ValidationReport`, `validate_document(doc, strict)`) com checagem de IDs duplicados e referências de gradiente/pattern/use/textPath/clip/mask/filter/animações
- ✅ **gradientUnits** serializa camelCase explícito; demais atributos compostos via helpers explícitos (`*_units_attr`)
- ✅ `parse_transform` completo (matrix/translate/scale/rotate/skewX/skewY), `parse_view_box`/`parse_length` robustos
- ✅ `PathData.raw` ignorado na serialização (`commands` é a fonte de verdade)
- ✅ Fallback de `width`/`height` a partir do `viewBox` quando ausentes
- ✅ Decoder Web Audio (`assets/audio_decoder.js`) corrigido (fase fixa por bin, janela Hann, overlap-add normalizado, reutilização de `AudioContext`)

#### qwen-svg-cli
- ✅ Binário `qwen-svg` com `clap` 4.5 (derive, env, string, wrap_help)
- ✅ Arquitetura modular: `main.rs` só faz parsing/dispatch; cada comando em `src/commands/`
- ✅ Comandos implementados:
  - `create` — image/video/text/audio/multimodal com metadados (**aceita `--language`**)
  - `edit` — **executa de verdade**: aplica `EditOperation` do core, grava o SVG quando `applied > 0`, reporta falhas por operação, exit ≠0 se houver falhas
  - `validate` — valida 1+ arquivos, relatório JSON/YAML/texto, **`--strict` funcional, exit code ≠0 se inválido, captura erro de I/O por arquivo, imprime warnings**
  - `render` — **PNG real** via `resvg` (`--background` hex, `--width`/`--height`/`--scale`); outros formatos falham explícito sem gravar placeholder
  - `extract` — stub explícito (`bail!("not implemented yet")`)
  - `compose` — stub explícito (`bail!("not implemented yet")`)
  - `mcp` — inicia servidor MCP (stdio/HTTP/SSE)
  - `completions` — bash/zsh/fish/powershell/elvish
- ✅ Formato de saída compartilhado (`--output-format text|json|yaml`) com `serde_yaml`
- ✅ Argumento `--output` reservado para caminho de arquivo; `--output-format` para formato da resposta
- ✅ Testes e2e: create+validate, JSON output
- ✅ **Saída JSON/YAML padronizada com `type` lowercase via `QwenSvgDocument::kind_name()`**

#### qwen-svg-mcp
- ✅ Servidor MCP com transporte **stdio** (feature `transport-io` do `rmcp` 0.2)
- ✅ Protocolo: `initialize`, `tools/list`, `tools/call`
- ✅ Ferramentas expostas: `create_svg` (async com `tokio::fs`), `validate_svg` (async, `--strict`, validação semântica do core)
- ✅ Schemas JSON auto-gerados via `schemars::schema_for!`
- ✅ Binário independente `qwen-svg-mcp` + integração via `qwen-svg mcp --transport stdio`
- ✅ Testes unitários: create, validate, schema generation
- ✅ **Case JSON lowercase/canônico, usa `QwenSvgDocument::kind_name()`, remove `document_type` duplicado**
- ✅ Tracing em stderr com ANSI desligado (não quebra stdio)

#### qwen-svg-gtk
- ✅ Compila sem erros (usa `gio::prelude::ApplicationExtManual` para `run()`)
- ✅ Estrutura Adwaita preservada (`QwenSvgApplication`, `QwenSvgWindow`)
- 🟡 Ainda usa o boilerplate `org.gnome.Example` — ver Pendências Estruturais
- ❌ **Não usa `qwen-svg-core`** — workspace member, mas sem dependência real ainda

---

## 🧱 Pré-Fase 3 (obrigatória, antes de `edit`/`render` reais)

> ✅ **CONCLUÍDA em `cbda785`** — todos os 5 itens abaixo implementados e validados (107 testes, fmt/clippy limpos).

Antes de entregar a Fase 3, três itens devem entrar como pré-requisito — eles eliminam refatoração dolorosa depois:

| # | Item | Por quê | Arquivos afetados |
|---|------|--------|-------------------|
| 3.1-Pré | ✅ **CI mínimo** (`.github/workflows/ci.yml`) — job separado para GTK4 vs. core/cli/mcp, rodando `fmt`, `clippy`, `test` a cada push/PR | Protege os 107 testes desde agora, sem depender da Fase 9 | `.github/workflows/ci.yml` ✅ criado |
| 3.2-Pré | ✅ **Modularizar `svg_parser.rs` (3 768 linhas) + atualizar `roxmltree` 0.12 → 0.21.3** antes de mexer na AST | Evita 5 módulos novos (`edit.rs`, `render.rs`, `video.rs`...) em cima de um monolito | `core/src/parser/*` (9 módulos), `core/src/serializer/*` (7 módulos), `impls.rs`; `svg_parser.rs` removido; API pública preservada |
| 3.3-Pré | ✅ **Unificar `EditOperation` no `qwen-svg-core`** (`core/src/edit.rs`) com `Serialize/Deserialize/JsonSchema/TS` | CLI e MCP compartilham exatamente o mesmo contrato | `core/src/edit.rs` ✅ criado; `cli/commands/edit.rs` usa `--ops-json`/`--ops-file`; `mcp/tools.rs` re-exporta do core |
| 3.4-Pré | ✅ **Trim de features tokio**: `full` → `macros, rt-multi-thread, fs, io-std, io-util, signal, sync, time` | Reduz tempo de compilação e tamanho do binário | `Cargo.toml` (workspace) |
| 3.5-Pré | **MCP incremental por fase** (ver Fase 7) — `edit_svg`+`render_svg`+sandbox+`e2e stdio` no fim da Fase 3 | Produto utilizável por Claude/Cursor já na Semana 3 | `mcp/tools.rs`, `mcp/server.rs`, `mcp/main.rs`, `cli/commands/mcp.rs` |

**Tasks pré-Fase 3 (estado real):**
- 3.1-Pré: ✅ `.github/workflows/ci.yml` criado com 2 jobs (`core-cli-mcp` sem GTK; `gtk` com `libgtk-4-dev`/`libadwaita-1-dev`), fmt + clippy + test a cada push/PR.
- 3.2-Pré: ✅ `svg_parser.rs` dividido em `core/src/parser/` (mod, lengths, defs, transform, style, elements, text, audio, paths) e `core/src/serializer/` (mod, common, defs, video, language, audio, multimodal) + `impls.rs`, **mantendo API pública** (`parse_qwen_svg`, `document_to_svg`, `parse_path_data`, `path_data_to_string`, `ParseError`, `Result`); `roxmltree` 0.12 → 0.21.3 sem mudanças de código (90 testes do core passaram de primeira).
- 3.3-Pré: ✅ `EditOperation` + 9 structs de payload em `core/src/edit.rs` (serde `tag="type"` snake_case + JsonSchema + TS); `mcp/tools.rs` re-exporta do core; CLI trocou o `ValueEnum` local por `--ops-json`/`--ops-file` parseando `Vec<EditOperation>` do core. 2 testes de round-trip JSON no core.
- 3.4-Pré: ✅ tokio `full`/`tracing` → `macros, rt-multi-thread, fs, io-std, io-util, signal, sync, time`; `cargo check --workspace --all-targets` passa.

---

## 📦 Arquitetura Rust (estado real)

```
qwen-svg/
├── Cargo.toml                         # Workspace Cargo (resolver = "2")
├── Cargo.lock
├── COPYING                            # GPL-3.0-or-later
├── meson.build                        # Build GTK/Flatpak existente
├── org.gnome.Example.json             # Manifest Flatpak (boilerplate a renomear)
├── data/                              # desktop/gschema/metainfo/service/ícones (boilerplate)
├── po/                                # Traduções (LINGUAS, POTFILES.in, meson.build)
├── .gitignore
├── README.md
├── ROTEIRO_CLI_TOOL_RUST.md
├── .github/workflows/ci.yml           # CI: jobs core/cli/mcp e GTK4 separados
└── crates/
    ├── qwen-svg-core/
    │   ├── Cargo.toml
    │   ├── bindings/                  # 82 tipos TypeScript exportados via ts-rs
    │   ├── assets/audio_decoder.js    # Decoder Web Audio
    │   ├── src/lib.rs                 # Re-exports públicos
    │   ├── src/types.rs               # Tipos multimodais (1 225 linhas)
    │   ├── src/document.rs            # create_document, CreateDocumentOptions, DocumentKind (173)
    │   ├── src/edit.rs                # EditOperation unificado CLI+MCP (216)
    │   ├── src/impls.rs               # impls inerentes (QwenSvgDocument, CodeAudio) (28)
    │   ├── src/parser/                # Parse SVG -> AST (ex-svg_parser.rs)
    │   │   ├── mod.rs               (437 — ParseError, parse_qwen_svg, parsers por modalidade)
    │   │   ├── lengths.rs           (176) ├── defs.rs (373) ├── transform.rs (107)
    │   │   ├── style.rs             (136) ├── elements.rs (475) ├── text.rs (262)
    │   │   ├── audio.rs             (63)  └── paths.rs (397 — PathScanner, parse_path_data)
    │   ├── src/serializer/            # AST -> SVG (ex-svg_parser.rs)
    │   │   ├── mod.rs               (42 — document_to_svg)
    │   │   ├── common.rs            (482) ├── defs.rs (334) ├── video.rs (222)
    │   │   ├── language.rs          (258) ├── audio.rs (83) └── multimodal.rs (44)
    │   ├── src/validation.rs          # ValidationReport, validate_document (370)
    │   └── tests/svg_parser.rs        # 18 testes de integração (857)
    ├── qwen-svg-cli/
    │   ├── Cargo.toml
    │   ├── src/main.rs                # Parsing, logging, dispatch (109)
    │   ├── src/output.rs              # OutputFormat (14)
    │   ├── src/commands/              # Um módulo por comando
    │   │   ├── mod.rs               (9)
    │   │   ├── create.rs            (130)
    │   │   ├── edit.rs              (103 — stub de execução)
    │   │   ├── validate.rs          (112)
    │   │   ├── render.rs            (140 — stub explícito)
    │   │   ├── extract.rs           (56 — stub)
    │   │   ├── compose.rs           (44 — stub)
    │   │   └── mcp.rs               (49)
    │   └── tests/cli.rs               # 2 testes e2e (49)
    ├── qwen-svg-mcp/
    │   ├── Cargo.toml
    │   ├── src/lib.rs                 (9)
    │   ├── src/main.rs                # Binário stdio (17)
    │   ├── src/server.rs              # ServerHandler + tools (274)
    │   └── src/tools.rs               # Parâmetros/resultados + schemas (305)
    └── qwen-svg-gtk/
        ├── Cargo.toml
        └── src/
            ├── lib.rs (8), main.rs (26), application.rs (114), config.rs (31), window.rs (69)
            ├── config.rs.in
            ├── meson.build
            ├── qwen-svg.gresource.xml
            ├── window.ui
            └── shortcuts-dialog.ui
```

---

## 🔧 Dependências Principais (Cargo.toml real + pendentes)

**Hoje (estado real):**
```toml
[workspace]
members = [
    "crates/qwen-svg-core",
    "crates/qwen-svg-cli",
    "crates/qwen-svg-mcp",
    "crates/qwen-svg-gtk",
]
resolver = "2"

[workspace.dependencies]
anyhow = "1.0"
thiserror = "1.0"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
ts-rs = "8.0"
schemars = "0.8"
quick-xml = { version = "0.31", features = ["serialize"] }

clap = { version = "4.5", features = ["derive", "env", "string", "wrap_help"] }
clap_complete = "4.5"
color-eyre = "0.6"

tokio = { version = "1.38", features = ["macros", "rt-multi-thread", "fs", "io-std", "io-util", "signal", "sync", "time"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }
rmcp = { version = "0.2", features = ["transport-io"] }

proptest = "1.2"
insta = { version = "1.34", features = ["json"] }
image = "0.25"
tempfile = "3.8"
```

**Dependências específicas por crate (estado real):**
- `qwen-svg-core`: `roxmltree = "0.21"`, `thiserror`, `serde`, `ts-rs`, `schemars`, `quick-xml`; dev: `serde_json`, `proptest`, `insta`, `image`.
- `qwen-svg-cli`: `qwen-svg-core`, `qwen-svg-mcp`, `clap`, `clap_complete`, `color-eyre`, `serde`, `serde_json`, **`serde_yaml = "0.9"`** (⚠️ pendente: trocar), `tokio`, `tracing`, `tracing-subscriber`; dev: `tempfile`.
- `qwen-svg-mcp`: `qwen-svg-core`, `anyhow`, `serde`, `serde_json`, `schemars = "0.8"`, `tokio`, `tracing`, `tracing-subscriber`, `rmcp`; dev: `tempfile`.
- `qwen-svg-gtk`: **`gettext-rs 0.7`**, **`gtk 0.9`** (package `gtk4`, `gnome_47`), **`adw 0.7`** (libadwaita, `v1_6`), **`dirs 5.0`**. ❌ **Sem `qwen-svg-core`** — pendência real.
- ❌ **`criterion` NÃO está declarado** (nem no workspace nem em nenhum crate).

**Dependências pendentes de declarar (por fase — v4.0):**
- **Fase 3** (CodeImage): **`kurbo`** (curvas Bézier/geometria/bbox — shared com Fase 5), **`flo_curves`** (boolean ops preservando curvas: `path_add`/`path_sub`/`path_intersect`), **`i_overlay`** ou **`i_curve`** (fallback/polygonal boolean ops + simplificação), **`geo`** (`Simplify`), **`resvg`** + **`tiny-skia`** (PNG). ❌ `lyon` **REMOVIDO** — não faz boolean ops nem simplificação (só tessellation/construção de paths).
- **Fase 4** (CodeVideo): **`gif`** (GIF animado) + render de frames via `resvg` pipado para o `ffmpeg` **do sistema** (`std::process::Command`, stdin RGBA/PNG) para MP4/WebM. ❌ `ffmpeg-next` **REMOVIDO** como caminho padrão — exige libav*-dev + clang/bindgen + pkg-config, quebra entre FFmpeg 6/7/8 e quebra Single Binary. Só usar como opção futura, se necessário.
- **Fase 5** (CodeLanguage): **`parley`** + **`fontdb`** (layout), **`ttf-parser`** + **`kurbo`** (ink), dataset de traços (ex.: Make Me a Hanzi p/ CJK) ou medial axis (fontes genéricas) p/ median.
- **Fase 6** (CodeAudio): **`symphonia`** (decode), **`rubato`** (resample/time-stretch/pitch), **`rustdct`** (DCT/MDCT/DST — encoder WAV/MP3 → CodeAudio), **`rustfft`** (ou `realfft`), `hound`/`mp3lame-encoder`/`shine` (encoder de saída — validar licença), **`wasm-bindgen`** no crate WASM.
- **Fase 8** (polish): `include_dir`, `notify`, `axum`, `rayon`, `diffx` (ou diff AST próprio).
- **Fase 9** (CI/CD): nenhuma nova dep de runtime — `gh`/`cargo-binstall`/`cargo-dist` no lado CI.
- **Estrutural**: `criterion` (benches), `proptest`/`insta` (já declarados, sem uso ainda).

---

## 📋 Referência completa (CLI + MCP + configuração)

### CLI — flags globais
| Flag | Significado |
|------|-------------|
| `-v` / `--verbose` | Logging debug (padrão: info), sempre em stderr, sem ANSI |
| `--output-format text\|json\|yaml` | Formato da resposta dos comandos (padrão: `text`) |

### CLI — comandos

#### `qwen-svg create <type>` — cria documento (✅ implementado)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<type>` | — | `image` \| `video` \| `text` \| `audio` \| `multimodal` |
| `--output` / `-o` | `output.svg` | Caminho do arquivo de saída |
| `--width` | `512` | Largura em px |
| `--height` | `512` | Altura em px |
| `--title` | — | Título (metadado) |
| `--description` | — | Descrição (metadado) |
| `--language` | — | Idioma BCP 47 (documentos text/language) |
| `--duration` | `5.0` | Duração em segundos (video/multimodal) |
| `--fps` | `30` | FPS (video/multimodal) |
| `--sample-rate` | `16000` | Amostragem Hz (audio/multimodal) |
| `--window-ms` | `64` | Tamanho de janela de análise (ms) |
| `--hop-ms` | `32` | Salto de análise (ms) |

Saída: arquivo SVG + `Created: <file> (<type>)` (ou JSON/YAML com `{file, type}`).

#### `qwen-svg edit <input>` — edição de documento (🟡 exigência de ops ✅; execução real ❌ stub)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<input>` | — | SVG de entrada |
| `--output` / `-o` | input (sobrescreve) | Saída; **sobrescreve o input se omitido** |
| `--op` | — | Operação (repetível) — valor enum local (a unificar com o core, Pré-Fase 3) |
| `--ops-file` | — | JSON com operações (lido, hoje só como checagem) |

Operações aceitas (enum local da CLI hoje): `add-path`, `remove-path`, `update-path`, `simplify-path`, `boolean-union`, `boolean-difference`, `boolean-intersection`, `group`, `ungroup`, `set-fill`, `set-stroke`, `set-opacity`, `set-transform`, `add-layer`, `remove-layer`, `move-to-layer`, `add-animation`, `remove-animation`, `add-keyframes`, `add-text`, `update-text`, `add-glyph-path`, `add-cosine-window`, `add-band-window`, `set-audio-params`.

Comportamento atual: exige `--op`/`--ops-file` (senão erro); lê o SVG; então retorna erro `"edit operations (--op/--ops-file) are not implemented yet"`.

#### `qwen-svg validate <inputs...>` — validação (✅ implementado)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<inputs...>` | — | 1+ arquivos SVG |
| `--strict` | `false` | Validação semântica estrita (schema Qwen-SVG) |
| `--report` / `-r` | — | Grava relatório JSON neste caminho |

Saída: texto (✓/✗ por arquivo + contagem), JSON ou YAML de lista de `{file, valid, errors, warnings, docType}`; **exit code ≠0 se qualquer arquivo falhar**.

#### `qwen-svg render <input>` — render (❌ stub explícito)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<input>` | — | SVG de entrada |
| `--output` / `-o` | (obrigatório) | Arquivo de saída |
| `--format` / `-f` | `png` | `png\|jpg\|webp\|mp4\|webm\|gif\|mp3\|wav\|flac\|ogg` |
| `--width` | — | Dimensão de raster |
| `--height` | — | Dimensão de raster |
| `--scale` | `1.0` | Fator multiplicativo |
| `--fps` | `30` | FPS (video) |
| `--codec` | `h264` | Codec de vídeo |
| `--crf` | `23` | Qualidade CRF (0–51, menor=melhor) |
| `--audio-format` | `wav` | `wav\|mp3\|flac\|ogg` (áudio) |

Comportamento atual: lê o SVG, valida parse, então retorna erro `"rendering <fmt> to <out> is not implemented yet"`. Não grava placeholder.

#### `qwen-svg extract <input>` — extração (❌ stub explícito)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<input>` | — | SVG de entrada |
| `--output-dir` / `-o` | `extracted` | Diretório de saída |
| `--what` / `-w` | `all` | `all\|paths\|gradients\|text\|animations\|audio\|fonts\|layers` |

#### `qwen-svg compose <inputs...>` — composição (❌ stub explícito)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `<inputs...>` | — | 1+ arquivos SVG |
| `--output` / `-o` | `composed.svg` | Arquivo de saída |
| `--mode` | `overlay` | `overlay\|sequence\|grid\|timeline` |

#### `qwen-svg mcp` — servidor MCP (🟡 stdio ✅; HTTP/SSE ❌)
| Flag | Padrão | Descrição |
|------|--------|-----------|
| `--transport` | `stdio` | `stdio\|http\|sse` |
| `--port` | `3000` | Porta HTTP/SSE |
| `--cors` | `false` | CORS permissivo para HTTP |

Comportamento: `stdio` sobe o servidor MCP (`McpServer::run_stdio`); `http`/`sse` retornam erro `"{transport} transport is not implemented yet"`.

#### `qwen-svg completions <shell>` — completions (✅ implementado)
Shells: `bash`, `zsh`, `fish`, `powershell`, `elvish`. Gera via `clap_complete` e imprime no stdout.

### MCP — ferramentas expostas (servidor stdio)

#### Ferramentas implementadas (✅)
| Ferramenta | Parâmetros | Resultado |
|------------|-----------|-----------|
| `create_svg` | `type:string` (image\|video\|text\|language\|audio\|multimodal), output:string, width:512, height:512, title?, description?, language?, duration:5.0, fps:30, sampleRate:16000, windowMs:64, hopMs:32` | `{file, type, success}` |
| `validate_svg` | `file:string, strict?:boolean` | `{file, valid, docType, errors[], warnings[]}` |

Binário: `qwen-svg-mcp` (independente) e `qwen-svg mcp --transport stdio`. Ambos incluem `tracing` em stderr, sem ANSI.

#### Ferramentas definidas, sem handler (❌ schemas existem, não expostas)
| Ferramenta | Parâmetros (schemas em `tools.rs`) |
|------------|------------------------------------|
| `edit_svg` | `file:string, operations: EditOperation[]` — `add_path{layerId,pathData,style?}`, `remove_path{elementId}`, `update_path{elementId,pathData}`, `set_fill{elementId,fill}`, `set_stroke{elementId,stroke}`, `set_opacity{elementId,opacity}`, `set_transform{elementId,transform.matrix[6]}`, `group{elementIds,groupId}`, `ungroup{groupId}`, `add_layer{name}`, `remove_layer{layerId}`, `add_animation{targetId,animation{attribute,from?,to?,values?,begin,dur,repeatCount,fill}}`, `add_text{layerId,text{x,y,content,fontFamily?,fontSize?,style?}}`, `add_cosine_window{window{atSeconds,gainOffsetDb,bins[{index,coefficient}]}}`, `add_band_window{window{atSeconds,gainDb,envelope[{index,energy}]}}` |
| `render_svg` | `file:string, output:string, format:string, width?, height?, scale?, fps?, codec?, crf?` → `{output, format, success}` |
| `extract_svg` | `file:string, outputDir:string, what:string` → `{outputDir, extracted[], success}` |

Obs.: `TOOLS` = `&["create_svg", "validate_svg"]`; `server.rs` expõe só essas 2 e responde `unknown tool` para as demais.

### Configuração do repositório (arquivos existentes)
| Arquivo/Pasta | Conteúdo |
|---------------|----------|
| `.gitignore` | `/target/`, `/.opencode/`, `org.gnome.Example.json~` |
| `Cargo.toml` (raiz) | Workspace resolver 2, 4 members, `[workspace.dependencies]`; metadados `repository = "https://github.com/john/Qwen-SVG"` (placeholder — ⚠️ corrigir) e `authors` (placeholder — ⚠️ corrigir) |
| `Cargo.lock` | Lockfile |
| `COPYING` | GPL-3.0-or-later |
| `README.md` | Visão geral; estado atual; comandos de verificação |
| `.git/config` | `origin = git@github.com:johnpetersa19/Qwen-SVG.git`; branch `rust-cli` rastreia `origin/rust-cli`; `main` preserva fork original |
| `meson.build` | Build GTK4/Flatpak |
| `org.gnome.Example.json` | Manifest Flatpak (ID `org.gnome.Example` — boilerplate a renomear) |
| `data/` | icons + desktop/gschema/metainfo/service (boilerplate) |
| `po/` | `LINGUAS`, `POTFILES.in` (lista `data/*.in`), `meson.build` |
| `crates/qwen-svg-gtk/src/` | `lib.rs`, `main.rs`, `application.rs`, `config.rs` (+ `config.rs.in`), `window.rs`, `meson.build`, `qwen-svg.gresource.xml`, `window.ui`, `shortcuts-dialog.ui` |
| `crates/qwen-svg-core/assets/` | `audio_decoder.js` |
| `crates/qwen-svg-core/bindings/` | 72 arquivos `.ts` exportados via `ts-rs` (nenhum script de geração automática no build atual) |

### Dependências de sistema (estado real vs. pendente)
| Sistema | Uso | Status |
|---------|-----|--------|
| `pkg-config`, GTK4 (`libgtk-4-dev`), libadwaita | `qwen-svg-gtk` | ✅ necessário para o crate GTK |
| `ffmpeg` (binário do sistema) | `render` MP4/WebM via pipe (Fase 4) | 🟡 pendente (sem `ffmpeg-next`) |
| `wasm32-unknown-unknown` target | `qwen-svg-wasm` (Fase 6) | ❌ pendente |
| `wasm-pack`/`wasm-bindgen-cli` | build WASM | ❌ pendente |

---

## 🚀 Fases de Desenvolvimento — Status Real

### **Fase 1: Core Types + SVG Parser + CLI Esqueleto** ✅ **CONCLUÍDA**
| Tarefa | Arquivo | Status |
|--------|---------|--------|
| 1.1 | `Cargo.toml` | ✅ Workspace + deps compartilhadas |
| 1.2 | `crates/qwen-svg-core/src/types.rs` | ✅ Tipos completos + `serde` + `ts-rs` |
| 1.3 | `crates/qwen-svg-core/src/svg_parser.rs` | ✅ Parser + serializer + path data |
| 1.4 | `crates/qwen-svg-core/src/document.rs` | ✅ Criação normalizada |
| 1.5 | `crates/qwen-svg-cli/src/main.rs` | ✅ Binário `qwen-svg` + dispatch |
| 1.6 | `crates/qwen-svg-cli/src/commands/` | ✅ 8 módulos isolados (inclui `mod.rs`) |

---

### **Fase 2: Correção de Bugs Críticos e Médios (Auditoria)** ✅ **CONCLUÍDA**

**Entregáveis validados:**
- 18 testes de regressão no core (round-trip layers ocultas, metadata, gradientes, transforms, viewBox/porcentagens, path data implícito/arc compacto/expoente/mutação, validação strict, video/language/audio round-trip, kind names lowercase)
- ✅ Bugs 1–17 corrigidos (tracing stderr, layers, edit exige ops, serialização completa CodeVideo/CodeLanguage/metadata, DocumentKind::Text, gradientUnits camelCase, parse_style, parser de path data robusto, path_data_to_string sempre formata commands, gradientes offset/%/style, parse_transform completo, view_box/length, validate --strict/exit code, render stub, DSP corrigido, JSON lowercase, ElementId lazy)
- ✅ Defs completo: tipos + parse + serialize para ClipPath, Mask, Filter, Pattern
- ✅ Validação de referências `Paint::PatternRef`
- ✅ `BlendMode` em kebab-case SVG
- ✅ Precedência `display`/`visibility` em `parse_layer` (style antes de atributo)
- ✅ `width`/`height` herdam do `viewBox` quando ausentes
- ✅ `audio_decoder.js`: `AudioContext` por SVG, overlap-add normalizado, resume de contexto suspenso
- ✅ `edit`/`extract`/`compose` retornam `bail!("not implemented yet")` explícito
- `cargo fmt` limpo, `cargo clippy` limpo
- **95 testes passam no workspace**

---

### **Fase 3: CodeImage - Edição Vetorial Completa** ✅ **CONCLUÍDA**
| Tarefa | Descrição | Dependências | Status |
|--------|-----------|--------------|--------|
| 3.1 | `CodeImage::add_path()`, `remove_element()`, `update_element()` | `kurbo` + tipos existentes | ✅ `apply_operations` (add/remove/update path, set fill/stroke/opacity/transform, group/ungroup, layers) |
| 3.2 | Gradientes: `LinearGradient`, `RadialGradient`, `GradientStop` | tipos já existem ✅ | ✅ `set_fill` aceita `GradientRef`/`PatternRef` |
| 3.3 | Grupos hierárquicos com transform/opacity/clip_path | `Element::Group` existe ✅ | ✅ group/ungroup com busca recursiva |
| 3.4 | Operações booleanas (union/difference/intersection) | **`flo_curves`** (curve-exact) | ✅ `geometry::boolean_op` + `EditOperation::BooleanOp` (catch_unwind p/ degenerados) |
| 3.5 | Path simplification | **`geo::Simplify`** + `flo_curves::fit_curve_loop` | ✅ `geometry::simplify_path` + `EditOperation::SimplifyPath` |
| 3.6 | Import SVG externo → `CodeImage` (preservar semântica) | parser atual ✅ | ✅ `parse_qwen_svg` + `apply_operations` |
| 3.7 | Export PNG via `resvg` + `tiny-skia` | `resvg` + `tiny-skia` | ✅ `render_png`/`render_svg_png` + CLI `render --format png` |

> ⚠️ **Nota técnica (vitoria de auditoria):**`lyon` **não** faz boolean ops nem simplificação — ficou **removido**. Usar `kurbo` (geometria/bbox) + `flo_curves` (boolean ops preservando curvas) ou `i_overlay`/`i_curve` (overlay polinomial de alta performance). flo_curves pode panicar em inputs degenerados — envolver com `catch_unwind` e/ou recorrer a i_overlay quando seus resultados divergirem do polygonal (padrão já usado por projetos sérios: flo_curves como "curve-exact lane" + i_overlay como "polygon lane" + verificação cruzada).

**API alvo:**
```rust
impl CodeImage {
    pub fn new(width: f32, height: f32) -> Self;
    pub fn add_path(&mut self, path: PathData, style: Style) -> ElementId;
    pub fn add_gradient(&mut self, grad: Gradient) -> GradientId;
    pub fn group(&mut self, ids: &[ElementId], transform: Transform) -> GroupId;
    pub fn boolean_op(&mut self, a: ElementId, b: ElementId, op: BooleanOp) -> ElementId;
    pub fn to_svg(&self) -> String;
    pub fn to_png(&self, scale: f32) -> Vec<u8>;
}
```

**Arquivos e configurações a criar/alterar (Fase 3):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `Cargo.toml` | ✏️ alterar | `kurbo`, `flo_curves`, `i_overlay` (ou `i_curve`), `geo`, `resvg`, `tiny-skia` |
| `crates/qwen-svg-core/Cargo.toml` | ✏️ alterar | Mesmas deps |
| `crates/qwen-svg-core/src/edit.rs` | 🆕 criar | `add_path`, `remove_element`, `update_element`, `group`, `add_gradient`, `boolean_op` (flo_curves + fallback), simplificação, import de SVG para `CodeImage` |
| `crates/qwen-svg-core/src/render.rs` | 🆕 criar | `render_png(document, size, scale, background)` via `resvg`+`tiny-skia`, `RenderOptions` |
| `crates/qwen-svg-core/src/lib.rs` | ✏️ alterar | Exportar `edit` e `render` |
| `crates/qwen-svg-cli/src/commands/edit.rs` | ✏️ alterar | Execução real (enum `EditOperation` unificado do core; `--ops-file`/`--ops-json`), persistir SVG e saída JSON/texto |
| `crates/qwen-svg-cli/src/commands/render.rs` | ✏️ alterar | Render real PNG (e SVG) via core; `--width`/`--height`/escala, erro claro, sem placeholder |
| `crates/qwen-svg-core/tests/edit.rs` | 🆕 criar | Testes de edição, grupos, boolean ops, round-trip pós-edição |
| `crates/qwen-svg-core/tests/render.rs` | 🆕 criar | Testes de PNG (dimensões, cabeçalho PNG, escala, background) |
| `crates/qwen-svg-cli/tests/cli.rs` | ✏️ alterar | E2E `edit` + `render` PNG |

**Entrega MCP desta fase (Fase 3 → MCP):** exponha `edit_svg` + `render_svg` (PNG) + sandbox `--root` + teste e2e stdio — **próximo passo imediato** (ver Fase 7, Incremental).

**Nota de contrato:** `add_path` gera id `path-N` com contador global (não previsível para o chamador) — o `edit_svg` do MCP deve reportar os ids criados no resultado.

---

### **Fase 4: CodeVideo - Animação + Export MP4** ❌ **PENDENTE**
| Tarefa | Descrição |
|--------|-----------|
| 4.1 | Runtime de `Animation` (target, property, values, timing) — tipos já existem/serializam ✅, falta aplicar |
| 4.2 | `KeyframeRule` + CSS `@keyframes` parsing |
| 4.3 | Timeline: sincronização, `begin`, `dur`, `repeatCount`, `fill` |
| 4.4 | Motion path: `offset-path`, `offset-distance`, `offset-rotate` |
| 4.5 | Render frames: `resvg` frame a frame → pipe RGBA/PNG para `ffmpeg` **do sistema** (stdin) → MP4/WebM; GIF animado via `gif` |
| 4.6 | Preview opcional: HTTP + WebSocket live reload |

> ⚠️ **Nota técnica (vitoria de auditoria):**`ffmpeg-next` **foi removido** como caminho padrão — dependência C/C++ massiva (libav*-dev + clang/bindgen + pkg-config) e desvantagens de multiplataforma/Single Binary. Usar binário `ffmpeg` do sistema via `std::process::Command` pipando frames. Manter `ffmpeg-next` só como feature opcional futura, se a dinâmica de produção exigir.

**Arquivos e configurações a criar/alterar (Fase 4):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `Cargo.toml` | ✏️ alterar | `gif`; **sem** `ffmpeg-next` no caminho padrão |
| `crates/qwen-svg-core/Cargo.toml` | ✏️ alterar | `gif`, `resvg`/`tiny-skia` (Fase 3); `ffmpeg-next` opcional futura |
| `crates/qwen-svg-core/src/video.rs` | 🆕 criar | Avaliação de timeline/keyframes/animations (`t`, `repeatCount`, `fill`), interpolação temporal, motion path (`offset-path`/`distance`/`rotate`), render de frame `t` |
| `crates/qwen-svg-core/src/video_export.rs` | 🆕 criar | Encoding MP4/WebM via pipe para `ffmpeg` do sistema (`std::process::Command`, stdin RGBA/PNG) + GIF animado via `gif` |
| `crates/qwen-svg-core/src/lib.rs` | ✏️ alterar | Exportar `video`, `video_export` |
| `crates/qwen-svg-core/tests/video.rs` | 🆕 criar | Timeline, interpolação, keyframes, motion path, smoke test de frames |
| `crates/qwen-svg-cli/src/commands/render.rs` | ✏️ alterar | `--format mp4\|webm\|gif`, `--fps`, `--duration`, `--frames`; erro orientando instalar `ffmpeg` se ausente; flag `--benchmark` (opcional) |
| `crates/qwen-svg-cli/Cargo.toml` | ✏️ alterar | Sem nova dep de C — `ffmpeg` é binário do sistema |
| `crates/qwen-svg-cli/src/commands/preview.rs` + `mod.rs` + `main.rs` | 🆕/✏️ criar/alterar | (Opcional 4.6) HTTP+WebSocket de preview |
| `crates/qwen-svg-cli/tests/cli.rs` | ✏️ alterar | E2E de frames/animação (MP4 quando `ffmpeg` disponível) |
| **Config de sistema/CI** | ⚙️ configurar | `ffmpeg` no PATH (Ubuntu: `ffmpeg`; macOS: `brew install ffmpeg`; Windows: WinGet/choco); CI instala via `ffmpeg` ou `apt` |

**Entrega MCP desta fase (Fase 4 → MCP):** `render_svg` cobre `mp4`/`webm`/`gif` (plug-in no handler já criado na Fase 3).

---

### **Fase 5: CodeLanguage - Texto e Caligrafia** ❌ **PENDENTE**
| Tarefa | Descrição |
|--------|-----------|
| 5.1 | `TextLayout` com `parley` + `fontdb` (RTL, vertical, bidi) |
| 5.2 | `<text>`/`<tspan>`/`<textPath>` → positioned glyphs |
| 5.3a | **Ink**: glifos de fonte → contornos (via `ttf-parser` + `kurbo`) |
| 5.3b | **Median** (ordem de traços caligráficos): **separado claramente de 5.3a** — usar dataset de traços (ex.: Make Me a Hanzi para CJK) ou algoritmo de esqueletização/medial axis para fontes genéricas |
| 5.4 | Edição de glifos: mover pontos, ajustar curvas Bézier |
| 5.5 | Font subsetting para embed no SVG |

> ⚠️ **Nota técnica (vitoria de auditoria):** `ttf-parser` só fornece contornos fechados (**ink**), não esqueleto/ordem de escrita (**median**). Não prometer "texto → stroke paths" num só passo. 5.3a é geometria, 5.3b é algorítmico/dataset.

**Arquivos e configurações a criar/alterar (Fase 5):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `Cargo.toml` | ✏️ alterar | `parley`, `fontdb`, `ttf-parser`, `kurbo`; `subsetter`/`harfbuzz_rs` (avaliar) |
| `crates/qwen-svg-core/Cargo.toml` | ✏️ alterar | Mesmas deps |
| `crates/qwen-svg-core/src/text.rs` | 🆕 criar | `TextLayouter` (shaping/bidi/RTL/vertical) → `textPath`/subpaths de ink/median |
| `crates/qwen-svg-core/src/calligraphy.rs` | 🆕 criar | 5.3a/5.3b — ink (geometria) + median (dataset ou medial axis), subsetting |
| `crates/qwen-svg-core/src/lib.rs` | ✏️ alterar | Exportar `text`, `calligraphy` |
| `crates/qwen-svg-core/tests/text.rs` | 🆕 criar | Layout, bidi, textPath, subsetting |
| `crates/qwen-svg-core/tests/calligraphy.rs` | 🆕 criar | Ink e median (com fixtures fiadas de fonte/dataset) |
| `crates/qwen-svg-core/assets/fonts/` | 🆕 criar | Fontes de teste (ou fixtures licenciadas) — sem assets, testes usam fixtures sintéticas |
| **Config de dataset** | ⚙️ configurar | Onde armazenar o dataset de traços (ex.: `crates/qwen-svg-core/assets/strokes/`); **verificar licença antes de commitar** |
| `crates/qwen-svg-cli/src/commands/edit.rs` | ✏️ alterar | Operações de edição de glifos/subset |
| `crates/qwen-svg-cli/src/commands/extract.rs` | ✏️ alterar | Extrair texto/glyph paths/font faces de `CodeLanguage` |

**Entrega MCP desta fase (Fase 5 → MCP):** `extract_svg` pode já extrair text/glyph_paths/fonts.

---

### **Fase 6: CodeAudio - Síntese de Áudio** 🟡 **PARCIAL**
| Tarefa | Status | Detalhes |
|--------|--------|----------|
| 6.1 | ✅/🟡 | `CodeAudio` tipos/metadata/script existem e serializam; bins coseno/banda existem nos tipos |
| 6.2 | ❌ | Encoder WAV/MP3 → CodeAudio (MDCT/DCT) — pendente em Rust; **agora com `rustdct`** |
| 6.3 | ✅ | Decoder JS (`core/assets/audio_decoder.js`) corrigido |
| 6.4 | ❌ | Decoder Rust (WASM) — pendente |
| 6.5 | ❌ | Export WAV/MP3: decode → process → encode (`hound`/`mp3lame-encoder`/`shine` ou sistema) — pendente |
| 6.6 | ❌ | Edição: gain, pitch shift (`rubato`), time-stretch, filtros — pendente |

> ⚠️ **Nota técnica (vitoria de auditoria):** `symphonia` (decode) e `rubato` (resample) **não** calculam DCT/MDCT/FFT. Adicionar explicitamente: **`rustdct`** (DCT Types 1/2/3/4 + DST + MDCT — encoder CodeAudio) e **`rustfft`** (ou `realfft`) para magnitude/FFT. Documentar **explicitamente o contrato de quantização** (`data-qwen-coeff-scale`) compartilhado entre Encoder Rust, Decoder JS e Decoder WASM.

**Contrato de quantização (`data-qwen-coeff-scale`)** — a definir na Fase 6:
| Parte | Papel |
|-------|-------|
| `CodeAudio` (core) | Serializa `data-qwen-coeff-scale` no bloco/script com os valores dos coeficientes (quantização/escala por bin) |
| Encoder Rust | Escreve `data-qwen-coeff-scale` no SVG com a escala real usada no encode |
| Decoder JS (`assets/audio_decoder.js`) | Lê `data-qwen-coeff-scale` e aplica a escala idêntica |
| Decoder WASM (Rust) | Lê `data-qwen-coeff-scale` e aplica a mesma escala |
| Validação | `validate_document` checa presença/coerência quando `has_audio` (strict) |

**Arquivos e configurações a criar/alterar (Fase 6):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `Cargo.toml` | ✏️ alterar | `symphonia` (decode), `rubato`, **`rustdct`** (DCT/MDCT/DST), **`rustfft`** ou `realfft`, encoder de saída (`hound` p/ WAV; `mp3lame-encoder`/`shine`/encoder externo p/ MP3), `wasm-bindgen` no crate WASM |
| `crates/qwen-svg-core/Cargo.toml` | ✏️ alterar | Mesmas deps |
| `crates/qwen-svg-core/src/audio.rs` | 🆕 criar | Encoder/decoder CodeAudio (MDCT/DCT, cosine/band windows), WAV/MP3 export, edição (gain/pitch/time-stretch/filtros), decode para `CodeAudio` |
| `crates/qwen-svg-core/src/audio_codec.rs` | 🆕 criar | Contrato `data-qwen-coeff-scale`: serialize/parse dos coeficientes + escala; usados por encoder/decoders |
| `crates/qwen-svg-core/src/lib.rs` | ✏️ alterar | Exportar `audio`, `audio_codec` |
| `crates/qwen-svg-core/tests/audio.rs` | 🆕 criar | Round-trip de áudio, DSP, export WAV, edição, contrato de quantization |
| `crates/qwen-svg-wasm/Cargo.toml` + `src/lib.rs` | 🆕 criar | Novo crate WASM (`cdylib`, `wasm32-unknown-unknown`) com decoder Rust + `wasm-bindgen`; adicionar ao `members` do workspace (ou fora para não quebrar build nativo) |
| `crates/qwen-svg-cli/src/commands/extract.rs` | ✏️ alterar | Extrair áudio (WAV/MP3) do SVG |
| `crates/qwen-svg-cli/src/commands/compose.rs` | ✏️ alterar | Compor áudio + imagem/vídeo |
| `crates/qwen-svg-cli/Cargo.toml` | ✏️ alterar | Dependências/features de áudio |
| **Config WASM** | ⚙️ configurar | `rustup target add wasm32-unknown-unknown`; `wasm-pack`/`wasm-bindgen-cli`; script `scripts/build-wasm.sh` (criar) |

**Entrega MCP desta fase (Fase 6 → MCP):** `render_svg` (com `wav`/`mp3`) e `extract_svg` (áudio + glyph paths + text) entram neste fim de fase.

---

### **Fase 7: MCP Server + Integração IA** 🟡 **PARCIAL (stdio + 2 tools)**
| Tarefa | Status | Detalhes |
|--------|--------|----------|
| 7.1 | ✅ | MCP Server com `rmcp` 0.2 |
| 7.2 | 🟡 | **stdio** ✅; HTTP+SSE ❌ (30 dias no roadmap) |
| 7.3 | 🟡 | `create_svg` ✅, `validate_svg` ✅; `edit_svg`, `render_svg`, `extract_svg` ❌ → **a entrega passa a ser incremental por fase** (ver abaixo) |
| 7.4 | ✅ | Schema JSON via `schemars` |
| 7.5 | 🟡 | Testado localmente (unit tests); teste e2e via stdio e Claude Desktop/Cursor ❌ |

#### MCP incremental por fase (v4.0 — antes era só Semana 7 ❌)
| Fase | O que MCP entrega |
|------|------------------|
| Pré-Fase 3 (3.3-Pré) | Contrato unificado de `EditOperation` em `qwen-svg-core` — CLI (`--ops-file`/`--ops-json`) e MCP (`edit_svg`) compartilham o mesmo tipo |
| **Fim Fase 3** | ✅ `edit_svg` + `render_svg` (PNG) + sandbox `--root` + teste e2e stdio — **produto utilizável por Claude Desktop/Cursor** |
| **Fim Fase 4** | `render_svg` com `mp4`/`webm`/`gif` |
| **Fim Fase 5** | `extract_svg` com `text`/`glyph_paths`/`fonts` |
| **Fim Fase 6** | `render_svg` com `wav`/`mp3`; `extract_svg` com `audio` |
| **Semana 7** | Transportes HTTP+SSE + lista completa de tools + testes de Claude Desktop |

**Arquivos e configurações a criar/alterar (Fase 7):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `crates/qwen-svg-mcp/src/tools.rs` | ✏️ alterar | Parâmetros/resultados/schemas de `edit_svg`, `render_svg`, `extract_svg`; **usar `EditOperation` do core** |
| `crates/qwen-svg-mcp/src/server.rs` | ✏️ alterar | Handlers async das 3 novas tools; sandbox `--root` (rejeitar path traversal/absolutos fora da raiz); logging em stderr |
| `crates/qwen-svg-mcp/src/main.rs` + `cli/commands/mcp.rs` | ✏️ alterar | Flag `--root <dir>` e seleção de transporte (stdio/HTTP/SSE) |
| `crates/qwen-svg-mcp/Cargo.toml` | ✏️ alterar | Feature do `rmcp` para HTTP/SSE (**confirmar nome exato na versão 0.2**; o roteiro anterior citava `server-side-http`) e deps HTTP se necessário |
| `crates/qwen-svg-mcp/tests/stdio.rs` | 🆕 criar | Teste e2e real: spawn do binário, JSON-RPC `initialize` → `tools/list` → `tools/call` via pipes |
| `crates/qwen-svg-mcp/tests/http_sse.rs` | 🆕 criar | Teste do transporte HTTP+SSE (se implementado) |
| `crates/qwen-svg-mcp/src/lib.rs` | ✏️ alterar | Expor helpers de sandbox/teste |
| `mcp.json` / docs | 🆕 criar | Exemplo de configuração para Claude Desktop/Cursor em `docs/mcp.md` ou `examples/` |

---

### **Fase 8: Recursos Avançados + Polish** ❌ **PENDENTE**
| Feature | Abordagem | Status |
|---------|-----------|--------|
| **Compose** | Merge `CodeImage`/`CodeVideo`/`CodeAudio` com timeline unificado | ❌ stub |
| **Templates** | `include_dir!` macro para embed `.svg` no binário | ❌ |
| **Diff/Patch** | `diffx` ou AST diff customizado | ❌ |
| **Watch Mode** | `notify` + `tokio` + `axum` + WebSocket | ❌ |
| **Batch CLI** | `rayon` para processamento paralelo de diretórios | ❌ |
| **Single Binary** | `cargo build --release --bins` + `strip` + `upx`/LTO | ❌ |
| **Shell Completions** | `clap_complete` (já funciona via `completions`) | ✅ |

**Arquivos e configurações a criar/alterar (Fase 8):**
| Arquivo | Ação | Conteúdo |
|---------|------|----------|
| `Cargo.toml` | ✏️ alterar | `include_dir`, `notify`, `axum`, `rayon`, `diffx` (ou diff AST próprio); `[profile.release]` com `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`; metadados `repository`/`authors` reais |
| `crates/qwen-svg-core/src/compose.rs` | 🆕 criar | Merge de documentos + timeline unificado |
| `crates/qwen-svg-core/src/templates.rs` + `crates/qwen-svg-core/assets/templates/*.svg` | 🆕 criar | Templates embutidos via `include_dir!` |
| `crates/qwen-svg-core/src/diff.rs` + `crates/qwen-svg-core/src/patch.rs` | 🆕 criar | Diff semântico entre ASTs + aplicação de patch |
| `crates/qwen-svg-core/src/lib.rs` | ✏️ alterar | Exportar `compose`, `templates`, `diff`, `patch` |
| `crates/qwen-svg-cli/src/commands/compose.rs` | ✏️ alterar | Implementação real do compose |
| `crates/qwen-svg-cli/src/commands/watch.rs` | 🆕 criar | Watch mode (`notify` + `axum` + WebSocket + live reload) |
| `crates/qwen-svg-cli/src/commands/batch.rs` | 🆕 criar | Processamento em lote com `rayon` (`--inputs`, `--output-dir`) |
| `crates/qwen-svg-cli/src/commands/diff.rs` / `template.rs` | 🆕 criar | Subcomandos `diff`/`template` (se expostos) |
| `crates/qwen-svg-cli/src/commands/mod.rs` + `src/main.rs` | ✏️ alterar | Registrar subcomandos `watch`, `batch`, `diff`, `template` e flags |
| `crates/qwen-svg-cli/Cargo.toml` | ✏️ alterar | `notify`, `axum`, `rayon`, `notify-debouncer-mini` (opcional) |
| `crates/qwen-svg-cli/tests/cli.rs` | ✏️ alterar | E2E batch/compose/diff/templates |
| `scripts/build-release.sh` | 🆕 criar | `cargo build --release --locked` + strip/upx opcional |

---

### **Fase 9: Distribuição + CI/CD** ❌ **PENDENTE**
| Plataforma | Método |
|------------|--------|
| Linux | `cargo-binstall`, Homebrew, Arch AUR |
| macOS | Homebrew, `cargo-binstall` |
| Windows | `cargo-binstall`, Scoop, Chocolatey |
| CI/CD | GitHub Actions matrix (ubuntu/macos/windows) → release assets |

| Tarefa/decisão | Ação |
|----------------|------|
| **Single binary vs. dois** | ⚠️ **Avaliar**: `qwen-svg mcp --transport stdio` já cobre tudo via um único binário `qwen-svg` — **entregar um único binário `qwen-svg`** (remove `qwen-svg-mcp`) simplifica Homebrew, AUR e Scoop. Alternativa: manter `qwen-svg-mcp` como alias/wrapper. |
| CI | `.github/workflows/ci.yml` (já criado no Pré-Fase 3) — estender com `cargo-dist`/release |
| `.github/workflows/release.yml` | 🆕 criar | Trigger em tag `v*`; matrix ubuntu/macos/windows; build `--release --locked`; empacotar binário(s); checksums; publicar GitHub Release |
| `dist-workspace.toml` (ou config `cargo-dist`) | 🆕 criar | Opcional se usar `cargo-dist` para instaladores/artefatos |
| `packaging/aur/PKGBUILD` | 🆕 criar | Receita Arch AUR |
| `packaging/homebrew/qwen-svg.rb` | 🆕 criar | Fórmula Homebrew (tarball + sha256) — 1 fórmula (único binário) |
| `packaging/scoop/qwen-svg.json` | 🆕 criar | Manifest Scoop |
| `packaging/chocolatey/qwen-svg.nuspec` | 🆕 criar | Opcional Chocolatey |
| `Cargo.toml` | ✏️ alterar | Corrigir `repository = "https://github.com/johnpetersa19/Qwen-SVG"` (hoje placeholder `john/Qwen-SVG`) e `authors`; adicionar `[profile.release]` |
| `.gitignore` | ✏️ alterar | Adicionar `/dist/`, `*.pdb`, artefatos de release/completions gerados se aplicável |
| `README.md` | ✏️ alterar | Instalação, uso real, estado das fases, badges CI |

---

## 🧱 Pendências Estruturais (não bloqueiam fases, mas devem entrar no plano)

| Item | Situação atual | Ação pendente | Arquivos afetados |
|------|----------------|---------------|-------------------|
| ✅ **CI mínimo** | `.github/workflows/ci.yml` criado (jobs core/cli/mcp + gtk) | **Pré-Fase 3 concluída** | — |
| ✅ **Modularizar svg_parser.rs** | `parser/` (9 módulos) + `serializer/` (7 módulos) + `impls.rs` | **Pré-Fase 3 concluída** | — |
| ✅ **Unificar EditOperation** | `core/src/edit.rs` compartilhado por CLI e MCP | **Pré-Fase 3 concluída** | — |
| ✅ **Trim de features tokio** | subset enxuto no workspace | **Pré-Fase 3 concluída** | — |
| ✅ **Atualizar `roxmltree`** | `0.21.3` | **Pré-Fase 3 concluída** | — |
| Substituir `serde_yaml` | `0.9` sem manutenção | Trocar por `serde_yml`/`serde_norway` ou serializar YAML no módulo `output.rs` | `cli/Cargo.toml`, `cli/src/commands/create.rs`, `cli/src/commands/validate.rs`, `cli/src/output.rs` |
| Renomear boilerplate GTK | `org.gnome.Example` em todo o app/data | Escolher App ID definitivo (ex.: `io.github.johnpetersa19.QwenSvg`), atualizar po/POTFILES.in | `meson.build`, `data/*`, `po/POTFILES.in`, `crates/qwen-svg-gtk/src/*`, `org.gnome.Example.json` |
| GTK usa core | ❌ | Adicionar `qwen-svg-core` ao `crates/qwen-svg-gtk/Cargo.toml` e chamá-lo no `window.rs` (ou documentar que o core é só CLI/MCP) | `crates/qwen-svg-gtk/Cargo.toml`, `application.rs`, `window.rs` |
| GTK headless | `qwen-svg-gtk --headless` não existe | Adicionar modo CLI/headless reaproveitando `qwen-svg-core` (ou documentar que a CLI é o modo headless) | `crates/qwen-svg-gtk/src/main.rs`, `application.rs` |
| Sandbox MCP | Tools aceitam qualquer path | Flag `--root` + canonicalização e bloqueio de escape da raiz — **entra na Fim da Fase 3** (ver Fase 7) | `mcp/src/server.rs`, `tools.rs`, `main.rs`, `cli/src/commands/mcp.rs` |
| Teste e2e MCP stdio | Só unit tests | Spawn real do binário + JSON-RPC via stdio — **entra na Fim da Fase 3** | `mcp/tests/stdio.rs` |
| Snapshots | `insta` declarado, sem uso | Snapshots do serializer/parse | `core/tests/snapshots/`, testes |
| Property tests | `proptest` declarado, sem uso | Gerar paths/transform/round-trip aleatórios | `core/tests/proptest.rs` (ou add em `svg_parser.rs`) |
| Benchmarks | `criterion` ausente | Adicionar `criterion` em dev-deps + `[[bench]]` | `Cargo.toml`, `core/Cargo.toml`, `core/benches/parser.rs` |
| `image` dev-dep | Declarado no core | Usar em testes de comparação de PNG (Fase 3) ou remover se não usar | `core/Cargo.toml` |

---

## 🧪 Testes e Qualidade — Estado Atual

```toml
# Dev dependencies já configuradas no workspace
[workspace.dependencies]
proptest = "1.2"
insta = { version = "1.34", features = ["json"] }
image = "0.25"
tempfile = "3.8"
# criterion NÃO está declarado ainda
```

| Tipo | Quantidade | Status |
|------|------------|--------|
| Unit tests (core types/parser/validation/edit contract) | 84 | ✅ inclui 2 testes de round-trip JSON do `EditOperation` + 10 exports TS |
| Integration tests (parser) | 18 | ✅ round-trip, modality, path data, validation |
| MCP unit tests | 3 | ✅ create, validate, schema |
| CLI e2e tests | 2 | ✅ create+validate, JSON output |
| **Total** | **107** | ✅ **todos passam** |

**Faltando:**
- [ ] Snapshot tests (`insta`) para SVG output (crate declarado, ainda não usado)
- [ ] Property tests (`proptest`) para geometria/boolean ops/round-trip (crate declarado, ainda não usado)
- [ ] Benchmarks (`criterion`) para parser, render, audio (crate **não declarado**)
- [ ] Testes de integração MCP com cliente real / e2e stdio
- [ ] Testes específicos das Fases 3–8 (edit, render PNG/MP4/GIF, text, audio, compose, diff, watch, batch)

---

## 🔗 Integração com Projeto GTK4 Existente

| Ponto | Status |
|-------|--------|
| Compartilhar `qwen-svg-core` | 🟡 workspace member, mas **não listado em `crates/qwen-svg-gtk/Cargo.toml`** — pendência real |
| CLI como "headless mode" | ❌ `qwen-svg-gtk --headless` não implementado (a CLI `qwen-svg` já cobre uso headless separadamente) |
| Preview na GTK app | ❌ CLI gera SVG → GTK abre (precisa IPC/arquivo) |
| Unificar binário | ❌ `cargo build --release --bins` gera dois binários (`qwen-svg`, `qwen-svg-mcp`) — **manter vs. unificar é decisão de Fase 9** |
| App ID / boilerplate | ❌ ainda `org.gnome.Example` |

---

## 📅 Cronograma Atualizado (baseado no real)

| Semana | Foco | Entregável Mínimo Viável |
|--------|------|--------------------------|
| 1-2 | **Fases 1 e 2** | ✅ **CONCLUÍDAS** — Core + Parser + CLI + MCP stdio + 17 bugs + 95 testes |
| 3 | **Pré-Fase 3** | ✅ **CONCLUÍDA** — CI, modularização, roxmltree 0.21.3, EditOperation unificado, trim tokio (107 testes) |
| 4 | **Fase 3** | ✅ **CONCLUÍDA** — render PNG, edit AST, boolean ops, simplify, MCP incremental (edit_svg/render_svg/sandbox/e2e) |
| 5 | **Fase 4** | `CodeVideo` runtime SMIL/keyframes + MP4/WebM (pipe `ffmpeg` do sistema) + GIF |
| 6 | **Fase 5** | `CodeLanguage` layout (`parley`/`fontdb`) + caligrafia ink (`ttf-parser`/`kurbo`) |
| 7 | **Fase 6** | `CodeAudio` encoder/decoder (`symphonia`/`rubato`/`rustdct`/`rustfft`) + WASM |
| 8-9 | **Fase 8/9** | Compose, Templates, Diff, Watch, Batch, single binary, CI/CD, Docs |
| Contínuo | **Estruturais** | Substituir `serde_yaml`, App ID GTK, snapshots/property/bench |

---

## 🎁 Próximos Passos Imediatos (prioridade)

1. ~~**Pré-Fase 3**~~ ✅ **CONCLUÍDA** (`cbda785`) — CI mínimo, `svg_parser.rs` modularizado, `roxmltree` 0.21.3, `EditOperation` unificado no core, tokio enxuto (107 testes).
2. ~~**`edit` real (AST)**~~ ✅ **CONCLUÍDO** (`190dd49`) — `apply_operations` com 11 ops + janelas de áudio; CLI executa de verdade.
3. ~~**`render` PNG**~~ ✅ **CONCLUÍDO** (`1cf3303`) — `resvg` 0.51 + `tiny-skia`, CLI `render --format png`.
4. **MCP Fase 3** — `edit_svg` + `render_svg` (PNG) + sandbox `--root` + teste e2e stdio → produto utilizável (Claude Desktop / Cursor).
5. **Fase 4** — MP4/WebM via pipe para `ffmpeg` do sistema + GIF animado (`gif`) + runtime de animação/timeline.

---

*Última auditoria: 18/12/2026*
*Versão: 4.3 — Fase 3 CONCLUÍDA (render PNG, edit AST, boolean ops flo_curves, simplify geo+fit_curve, MCP incremental com sandbox; 136 testes)*

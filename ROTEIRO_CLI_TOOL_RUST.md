# Roteiro: Qwen-SVG CLI Tool (Rust)
**Ferramenta de linha de comando em Rust para IAs editarem/criarem SVG multimodal localmente**

---

## 🎯 Objetivo
Criar uma CLI em **Rust** (integrada ao projeto GTK4 existente) que permita a IAs manipular arquivos Qwen-SVG (CodeImage, CodeVideo, CodeLanguage, CodeAudio) **localmente**, sem consumir tokens de API.

---

## ✅ Auditoria — 18/12/2026

### Resumo do estado real
| Métrica | Valor |
|---------|-------|
| Crates no workspace | 4 (`qwen-svg-core`, `qwen-svg-cli`, `qwen-svg-mcp`, `qwen-svg-gtk`) |
| Arquivos Rust | 26 |
| Linhas de código Rust | ~5 600 |
| Testes totais | 82 (59 unit + 18 integration + 3 MCP + 2 CLI e2e) |
| `cargo fmt --check` | ✅ passa |
| `cargo check --workspace --all-targets` | ✅ passa |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ passa |
| `cargo test --workspace --all-targets` | ✅ 82 passed |

### O que **já está implementado** (Fase 1 completa + Fase 2 bugs corrigidos + parte da Fase 6)

#### qwen-svg-core
- ✅ Tipos multimodais completos: `CodeImage`, `CodeVideo`, `CodeLanguage`, `CodeAudio`, `QwenSvgDocument` (enum com 5 variantes)
- ✅ Elementos SVG: `Path`, `Rect`, `Circle`, `Ellipse`, `Polygon`, `Polyline`, `Line`, `Group`, `Text`, `TSpan`, `TextPath`, `Use`, `Image`
- ✅ Path data estruturado: `PathCommand` (M, L, H, V, C, S, Q, T, A, Z) + parser/serializer robusto (coordenadas implícitas, flags compactas de arco, expoentes válidos)
- ✅ Gradientes (linear/radial), `Defs`, `Layer`, `Style`, `Paint`, `Color`, `Transform`, `ViewBox`
- ✅ Metadados por modalidade + `ElementId` tipado
- ✅ Parser SVG → AST (`parse_qwen_svg`) usando `roxmltree`
- ✅ Serializer AST → SVG (`document_to_svg`) usando `quick-xml`
- ✅ Marcadores de modalidade (`data-qwen-code-*`) preservados no round-trip
- ✅ Criação normalizada de documentos (`create_document`, `CreateDocumentOptions`, `DocumentKind`)
- ✅ Suporte a multimodal (vários documentos dentro de um `<svg>` wrapper)
- ✅ Exportação TypeScript via `ts-rs` (59 tipos exportados)
- ✅ JSON Schema via `schemars` para MCP
- ✅ **Validação semântica centralizada** (`validation.rs`: `ValidationReport`, `validate_document(doc, strict)`)
- ✅ **Layers marcadas** (`data-qwen-layer="true"`) com name/locked/visible preservados no round-trip
- ✅ **gradientUnits** serializa camelCase explícito (`objectBoundingBox`/`userSpaceOnUse`)

#### qwen-svg-cli
- ✅ Binário `qwen-svg` com `clap` 4.5 (derive, env, string, wrap_help)
- ✅ Arquitetura modular: `main.rs` só faz parsing/dispatch; cada comando em `src/commands/`
- ✅ Comandos implementados:
  - `create` — image/video/text/audio/multimodal com metadados (**aceita `--language`**)
  - `edit` — **exige operações (`--op`/`--ops-file`), não sobrescreve sem elas**
  - `validate` — valida 1+ arquivos, relatório JSON/YAML/texto, **`--strict` funcional, exit code ≠0 se inválido, captura erro de I/O por arquivo, imprime warnings**
  - `render` — **stub explícito sem stdout poluído e sem gravar placeholder**
  - `extract` — stub (JSON lowercase)
  - `compose` — stub (JSON lowercase)
  - `mcp` — inicia servidor MCP (stdio/HTTP/SSE)
  - `completions` — bash/zsh/fish/powershell/elvish
- ✅ Formato de saída compartilhado (`--output-format text|json|yaml`)
- ✅ Argumento `--output` reservado para caminho de arquivo; `--output-format` para formato da resposta
- ✅ Testes e2e: create+validate, JSON output
- ✅ **Saída JSON/YAML padronizada com `type` lowercase via `kind_name()`**

#### qwen-svg-mcp
- ✅ Servidor MCP com transporte **stdio** (feature `transport-io` do `rmcp` 0.2)
- ✅ Protocolo: `initialize`, `tools/list`, `tools/call`
- ✅ Ferramentas expostas:
  - `create_svg` — cria documento no FS (**async com `tokio::fs`, aceita `language`**)
  - `validate_svg` — valida arquivo no FS (**async, `--strict`, validação semântica do core**)
- ✅ Schemas JSON auto-gerados via `schemars::schema_for!`
- ✅ Binário independente `qwen-svg-mcp` + integração via `qwen-svg mcp --transport stdio`
- ✅ Testes unitários: create, validate, schema generation
- ✅ **Case JSON lowercase/canônico, usa `QwenSvgDocument::kind_name()`, remove `document_type` duplicado**

#### qwen-svg-gtk
- ✅ Compila sem erros (usa `gio::prelude::ApplicationExtManual` para `run()`)
- ✅ Estrutura Adwaita preservada (`QwenSvgApplication`, `QwenSvgWindow`)

---

## 📦 Arquitetura Rust (estado real)

```
qwen-svg/
├── Cargo.toml                         # Workspace Cargo (resolver = "2")
├── crates/
│   ├── qwen-svg-core/
│   │   ├── src/lib.rs                 # Re-exports públicos
│   │   ├── src/types.rs               # Tipos multimodais (CodeImage, Video, Language, Audio, Element, PathData, etc.)
│   │   ├── src/document.rs            # create_document, CreateDocumentOptions, DocumentKind
│   │   ├── src/svg_parser.rs          # parse_qwen_svg, document_to_svg, parse_path_data, path_data_to_string
│   │   ├── src/validation.rs          # ValidationReport, validate_document (NOVO)
│   │   └── tests/svg_parser.rs        # 18 testes de integração (round-trip, modality markers, path parsing, validation)
│   ├── qwen-svg-cli/
│   │   ├── src/main.rs                # Parsing, logging, dispatch (107 linhas)
│   │   ├── src/output.rs              # OutputFormat enum
│   │   └── src/commands/              # Um módulo por comando
│   │       ├── create.rs      (121 linhas)
│   │       ├── edit.rs        (118 linhas)
│   │       ├── validate.rs    (100 linhas)
│   │       ├── render.rs      (169 linhas)
│   │       ├── extract.rs     (82 linhas)
│   │       ├── compose.rs     (71 linhas)
│   │       └── mcp.rs         (49 linhas)
│   │   └── tests/cli.rs       # 2 testes e2e
│   ├── qwen-svg-mcp/
│   │   ├── src/lib.rs
│   │   ├── src/main.rs                # Binário stdio
│   │   ├── src/server.rs              # ServerHandler + tools (269 linhas)
│   │   └── src/tools.rs               # Parâmetros/resultados + schemas
│   └── qwen-svg-gtk/
│       └── src/                       # App GTK4/Adwaita (inalterada funcionalmente)
├── .gitignore
├── README.md
└── ROTEIRO_CLI_TOOL_RUST.md
```

---

## 🔧 Dependências Principais (Cargo.toml real)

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
# CLI
clap = { version = "4.5", features = ["derive", "env", "string", "wrap_help"] }
clap_complete = "4.5"
color-eyre = "0.6"

# Core e SVG
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
ts-rs = "8.0"
schemars = "0.8"
roxmltree = "0.12"
quick-xml = { version = "0.31", features = ["serialize"] }
thiserror = "1.0"

# MCP e async
rmcp = { version = "0.2", features = ["transport-io"] }
tokio = { version = "1.38", features = ["full", "tracing"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }

# Dev dependencies (por crate)
# qwen-svg-core: proptest, insta, image
# qwen-svg-cli: tempfile
# qwen-svg-mcp: tempfile
```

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
| 1.6 | `crates/qwen-svg-cli/src/commands/` | ✅ 7 módulos isolados |

**Entregáveis validados:**
- `qwen-svg create image --help` ✅
- `qwen-svg create image/video/text/audio/multimodal` ✅
- `qwen-svg validate arquivo.svg` ✅ (texto/JSON/YAML)
- `qwen-svg --output-format json validate ...` ✅
- Round-trip parser/serializer preserva modalidade ✅
- MCP stdio handshake + tools/list + tools/call ✅

---

### **Fase 2: Correção de Bugs Críticos e Médios (Auditoria)** ✅ **CONCLUÍDA**
| Bug | Descrição | Arquivo | Status |
|-----|-----------|---------|--------|
| 1 | Tracing em stdout quebrando MCP stdio | `cli/main.rs`, `mcp/main.rs` | ✅ stderr + ANSI off |
| 2 | Round-trip Layer: aninhamento `<g>` infinito + layers ocultas perdidas | `core/svg_parser.rs` | ✅ `data-qwen-layer`, `display="none"` |
| 3 | `edit` sobrescreve sem operações | `cli/commands/edit.rs` | ✅ exige `--op`/`--ops-file` |
| 4 | Perda de dados `CodeVideo`/`CodeLanguage`/metadata | `core/svg_parser.rs` | ✅ serialização completa |
| 5 | `DocumentKind::Text` coloca title em `primary_language` | `core/document.rs` | ✅ `--language` separado |
| 6 | `gradientUnits` em lowercase inválido | `core/svg_parser.rs` | ✅ camelCase explícito |
| 7 | `parse_style` precedência invertida + round-trip quebrado | `core/svg_parser.rs` | ✅ atributos < style inline |
| 8 | `parse_path_data` rejeita paths válidos | `core/svg_parser.rs` | ✅ parser robusto reescrito |
| 9 | `path_data_to_string` ignora mutações se `raw` preenchido | `core/svg_parser.rs` | ✅ sempre formata `commands` |
| 10 | Parsing gradientes: offset/%, style em `<stop>` | `core/svg_parser.rs` | ✅ corrigido |
| 11 | `parse_transform` ignora translate/scale/rotate/skew | `core/svg_parser.rs` | ✅ completo |
| 12 | `parse_view_box` falha com vírgulas, `parse_length` hardcoded 512 para % | `core/svg_parser.rs` | ✅ corrigido |
| 13 | `validate` ignora `--strict`, exit code 0 sempre, aborta em I/O | `cli/commands/validate.rs` | ✅ strict, exit code ≠0, I/O por arquivo |
| 14 | `render` polui stdout + grava placeholder | `cli/commands/render.rs` | ✅ stub explícito |
| 15 | DSP `audio_decoder.js`: fase aleatória, sem Hann, AudioContext leak | `core/assets/audio_decoder.js` | ✅ corrigido |
| 16 | Case JSON inconsistente CLI vs MCP | `cli/commands/*.rs`, `mcp/server.rs` | ✅ `kind_name()` lowercase |
| 17 | `ElementId::generate` eager em `parse_element` | `core/svg_parser.rs` | ✅ lazy com `unwrap_or_else` |

**Entregáveis validados:**
- 18 testes de regressão no core (round-trip layers ocultas, metadata, gradientes, transforms, viewBox/porcentagens, path data implícito/arc compacto/expoente/mutação, validação strict, video/language/audio round-trip, kind names lowercase)
- `cargo fmt` limpo, `cargo clippy --workspace --all-targets -- -D warnings` limpo
- **82 testes passam no workspace**

---

### **Fase 3: CodeImage - Edição Vetorial Completa** ❌ **PENDENTE**
| Tarefa | Descrição | Dependências |
|--------|-----------|--------------|
| 3.1 | `CodeImage::add_path()`, `remove_element()`, `update_element()` | `lyon` path ops |
| 3.2 | Gradientes: `LinearGradient`, `RadialGradient`, `GradientStop` | tipos já existem |
| 3.3 | Grupos hierárquicos com transform/opacity/clip_path | `Element::Group` existe |
| 3.4 | Operações booleanas (union, difference, intersection) | `lyon::boolean` |
| 3.5 | Path simplification | `lyon::path::simplify` |
| 3.6 | Import SVG externo → `CodeImage` (preservar semântica) | parser atual |
| 3.7 | Export PNG via `resvg` + `tiny-skia` | `resvg` feature `png` |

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

---

### **Fase 4: CodeVideo - Animação + Export MP4** ❌ **PENDENTE**
| Tarefa | Descrição |
|--------|-----------|
| 4.1 | `Animation` struct completa (target, property, values, timing) |
| 4.2 | `KeyframeRule` + CSS `@keyframes` parsing |
| 4.3 | Timeline: sincronização, `begin`, `dur`, `repeatCount`, `fill` |
| 4.4 | Motion path: `offset-path`, `offset-distance`, `offset-rotate` |
| 4.5 | Render frames: `resvg` frame a frame → `ffmpeg-next` encode MP4 |
| 4.6 | Preview opcional: HTTP + WebSocket live reload |

---

### **Fase 5: CodeLanguage - Texto e Caligrafia** ❌ **PENDENTE**
| Tarefa | Descrição |
|--------|-----------|
| 5.1 | `TextLayout` com `parley` + `fontdb` (RTL, vertical, bidi) |
| 5.2 | `<text>`/`<tspan>`/`<textPath>` → positioned glyphs |
| 5.3 | Caligrafia: texto → stroke paths (median + ink) via `ttf-parser` + `kurbo` |
| 5.4 | Edição de glifos: mover pontos, ajustar curvas Bézier |
| 5.5 | Font subsetting para embed no SVG |

---

### **Fase 6: CodeAudio - Síntese de Áudio** ❌ **PENDENTE**
| Tarefa | Descrição |
|--------|-----------|
| 6.1 | `CodeAudio` struct completa (cosine/band windows) |
| 6.2 | **Encoder**: WAV/MP3 → CodeAudio (MDCT/DCT) |
| 6.3 | **Decoder JS**: `<script>` TypeScript para Web Audio API |
| 6.4 | **Decoder Rust (WASM)**: `wasm32-unknown-unknown` + `wasm-bindgen` |
| 6.5 | Export MP3/WAV: `symphonia` decode → process → encode |
| 6.6 | Edição: gain, pitch shift (`rubato`), time-stretch, filtros |

---

### **Fase 7: MCP Server + Integração IA** 🟡 **PARCIAL (stdio + 2 tools)**
| Tarefa | Status | Detalhes |
|--------|--------|----------|
| 7.1 | ✅ | MCP Server com `rmcp` 0.2 |
| 7.2 | 🟡 | **stdio** ✅ | HTTP+SSE ❌ |
| 7.3 | 🟡 | `create_svg` ✅, `validate_svg` ✅ | `edit_svg`, `render_svg`, `extract_svg` ❌ |
| 7.4 | ✅ | Schema JSON via `schemars` |
| 7.5 | 🟡 | Testado localmente | Claude Desktop/Cursor ❌ |

**Próximos passos Fase 7:**
1. Adicionar `edit_svg` (receber operações estruturadas)
2. Adicionar `render_svg` (delegar para Fase 3/4/6)
3. Adicionar `extract_svg` (delegar para Fase 8)
4. Implementar transporte HTTP+SSE (feature `server-side-http` do `rmcp`)
5. Testar com Claude Desktop (`mcp.json`)

---

### **Fase 8: Recursos Avançados + Polish** ❌ **PENDENTE**
| Feature | Abordagem |
|---------|-----------|
| **Compose** | Merge `CodeImage`/`CodeVideo`/`CodeAudio` com timeline unificado |
| **Templates** | `include_dir!` macro para embed `.svg` no binário |
| **Diff/Patch** | `diffx` ou AST diff customizado |
| **Watch Mode** | `notify` + `tokio` + `axum` + WebSocket |
| **Batch CLI** | `rayon` para processamento paralelo de diretórios |
| **Single Binary** | `cargo build --release --bins` + `strip` + `upx` |
| **Shell Completions** | `clap_complete` (já funciona via `completions` command) |

---

### **Fase 9: Distribuição + CI/CD** ❌ **PENDENTE**
| Plataforma | Método |
|------------|--------|
| Linux | `cargo-binstall`, Homebrew, Arch AUR |
| macOS | Homebrew, `cargo-binstall` |
| Windows | `cargo-binstall`, Scoop, Chocolatey |
| CI/CD | GitHub Actions matrix (ubuntu/macos/windows) → release assets |

---

## 🧪 Testes e Qualidade — Estado Atual

```toml
# Dev dependencies já configuradas
[workspace.dependencies]
proptest = "1.2"
insta = { version = "1.34", features = ["json"] }
image = "0.25"
tempfile = "3.8"
criterion = "0.5"  # ainda não usado
```

| Tipo | Quantidade | Status |
|------|------------|--------|
| Unit tests (core types) | 59 | ✅ `ts-rs` export bindings |
| Integration tests (parser) | 18 | ✅ round-trip, modality, path data, validation |
| MCP unit tests | 3 | ✅ create, validate, schema |
| CLI e2e tests | 2 | ✅ create+validate, JSON output |
| **Total** | **82** | ✅ **todos passam** |

**Faltando:**
- [ ] Snapshot tests (`insta`) para SVG output
- [ ] Property tests (`proptest`) para geometria/boolean ops
- [ ] Benchmarks (`criterion`) parser, render, audio
- [ ] Testes de integração MCP com cliente real

---

## 🔗 Integração com Projeto GTK4 Existente

| Ponto | Status |
|-------|--------|
| Compartilhar `qwen-svg-core` | ✅ workspace member |
| CLI como "headless mode" | ❌ `qwen-svg-gtk --headless` não implementado |
| Preview na GTK app | ❌ CLI gera SVG → GTK abre (precisa IPC/arquivo) |
| Unificar binário | ❌ `cargo build --release --bins` gera dois binários |

---

## 📅 Cronograma Atualizado (baseado no real)

| Semana | Foco | Entregável Mínimo Viável |
|--------|------|--------------------------|
| 1 | **Fase 1** | ✅ **CONCLUÍDA** — Core + Parser + CLI + MCP stdio |
| 2 | **Fase 2** | ✅ **CONCLUÍDA** — 17 bugs críticos/médios corrigidos, 82 testes |
| 3 | **Fase 3** | `edit` real + `render` PNG (`resvg`) |
| 4 | **Fase 4** | `CodeVideo` SMIL + MP4 export |
| 5 | **Fase 5** | `CodeLanguage` layout + caligrafia |
| 6 | **Fase 6** | `CodeAudio` encoder/decoder + MP3/WAV |
| 7 | **Fase 7** | MCP completo (5 tools + HTTP/SSE + testado c/ Claude) |
| 8-9 | **Fase 8/9** | Compose, Templates, Watch, Single binary, CI/CD, Docs |

---

## 🎁 Próximos Passos Imediatos (prioridade)

1. **`edit` real** — implementar `add_path`, `remove_element`, `update_element`, `boolean_op` sobre a AST do core (usa `lyon`).
2. **`render` PNG** — integrar `resvg` + `tiny-skia` no comando `render`; remover placeholder.
3. **MCP tools restantes** — `edit_svg`, `render_svg`, `extract_svg` + transporte HTTP/SSE.
4. **Snapshots + Property tests** — `insta` para serializer, `proptest` para path ops.
5. **Batch CLI** — `qwen-svg create image --inputs dir/*.svg --output-dir out/`.

---

*Última auditoria: 18/12/2026*
*Versão: 3.0 — Estado real pós-Fase 2 (bugs corrigidos)*

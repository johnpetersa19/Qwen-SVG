# Qwen-SVG

Ferramenta local em Rust para criar, editar e validar documentos Qwen-SVG sem consumir tokens de uma API de imagem.

## Workspace

- `qwen-svg-core`: tipos multimodais, criação de documentos, parser e serializer SVG.
- `qwen-svg-cli`: binário `qwen-svg` com comandos `create`, `edit`, `validate`, `render`, `extract`, `compose`, `mcp` e `completions`.
- `qwen-svg-mcp`: servidor MCP por stdio com as ferramentas `create_svg` e `validate_svg`.
- `qwen-svg-gtk`: aplicação GTK4/Adwaita.

## Uso rápido

```bash
source "$HOME/.cargo/env"
cargo build --workspace

# Ajuda da CLI
cargo run -p qwen-svg-cli -- --help

# Criar e validar um documento
cargo run -p qwen-svg-cli -- create image --output output.svg --width 640 --height 480
cargo run -p qwen-svg-cli -- validate output.svg

# Iniciar o servidor MCP por stdio
cargo run -p qwen-svg-cli -- mcp --transport stdio
```

## Verificação

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace --all-targets
```

## Estado atual

A Fase 1 está implementada: workspace modular, tipos centrais, parser/serializer, CLI esqueleto e servidor MCP inicial. `render`, `extract`, `compose` e a aplicação completa das operações de `edit` ainda são stubs das fases seguintes.

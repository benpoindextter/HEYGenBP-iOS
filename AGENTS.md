# AGENTS.md — guia de setup para agentes (Codex, etc.)

Leia isto antes de mexer no projeto. O README.md é para quem vai *usar* o
app no Mac; este arquivo é para quem vai *compilar/alterar* o código.

## O que é

Reescrita em Rust do app "HeyGen Video App" (originalmente Python +
PyInstaller, só Windows), para rodar nativamente no Mac. O comportamento
alvo (tamanhos de janela, cores, textos, regras da fila) está documentado
em `MECHANICS.md`, extraído por engenharia reversa do app original — ao
mudar o comportamento da UI, cheque `MECHANICS.md` primeiro para não
divergir sem querer do que já foi validado.

- Linguagem: Rust (edition 2021), binário único `video-falante`.
- UI: `egui`/`eframe` 0.31 — Metal/wgpu no Mac, OpenGL/glow no Windows/Linux.
- Build do Mac: só acontece via GitHub Actions (`.github/workflows/macos.yml`),
  em runners `macos-latest`, usando `build-mac.sh`. Não existe toolchain da
  Apple nesta máquina Windows, então **não tente compilar para macOS aqui**.
- Repositório no GitHub: `benpoindextter/HEYGenBP-iOS` (privado). Cada push
  em `main` dispara o build do Mac e publica `Video-Falante-Mac.dmg` em
  Releases, em ~15 minutos.

## Setup nesta máquina Windows (já verificado em 31/12/2026)

Ferramentas já instaladas e confirmadas funcionando:

- `rustup` com o toolchain `stable-x86_64-pc-windows-gnu` (ativo/default).
- Targets instalados: `x86_64-pc-windows-gnu`, `aarch64-apple-darwin`
  (este último só existe para referência/paridade com o CI; não compila
  para Mac sem o SDK da Apple, que não dá para instalar no Windows).
- `cargo check` e `cargo build` rodam limpos, sem dependências de sistema
  faltando.

Passo único antes do primeiro build (ou se mudar de conta/PC):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\setup-windows.ps1
```

Isso gera `.cargo\config.toml` (fora do git de propósito — o caminho é
específico de cada conta Windows). Depois disso:

```powershell
cargo build     # ou: cargo run
```

### Por que esse script existe (a única parte não óbvia do projeto)

O toolchain `stable-x86_64-pc-windows-gnu` do rustup não vem com a
biblioteca de import de `shlwapi.dll`, que o `egui` (via `rfd`/`winapi`)
precisa no link. A correção tem três peças:

1. `winlibs/libshlwapi.a` — a lib que falta (vai commitada no repo, não é
   específica de máquina nenhuma).
2. `build.rs` — adiciona `winlibs/` ao caminho de busca do linker (também
   portátil, usa `CARGO_MANIFEST_DIR`).
3. `.cargo/config.toml` — aponta o `dlltool` certo para o rustc. Essa é a
   única peça com caminho absoluto (`C:\Users\<conta>\.rustup\...`), por
   isso fica de fora do git e é gerada pelo `scripts\setup-windows.ps1`.

Sem rodar o script numa conta/máquina nova, `cargo build` falha no link
por falta do `dlltool` (não por falta do `libshlwapi.a`, que já vem no
repo).

## O que NÃO existe aqui e não precisa existir

- Xcode / SDK da Apple — o Mac é montado só no GitHub Actions.
- Docker — o app tem UI nativa (egui/glow), não faz sentido containerizar
  o build local; a "reprodutibilidade" do ambiente Windows é resolvida
  pelo `rust-toolchain` já fixado + `scripts\setup-windows.ps1`, e a do
  Mac já é 100% reprodutível (sempre a mesma imagem `macos-latest` do
  GitHub).

## Convenções do repo

- `.gitignore` separa claramente: arquivos de estudo do app original
  (`_evidence_*`, `_tools`), artefatos de build (`target`, `dist`) e
  helpers *desta máquina* (`.cargo`, `ENVIAR-PARA-GITHUB.*`). `winlibs/`
  foi tirado dessa lista porque não é específico de máquina — precisa
  estar versionado para o projeto ser clonável em outro PC/conta.
- Mensagens de commit em português, uma mudança por commit.

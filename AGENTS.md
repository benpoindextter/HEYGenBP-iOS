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
- Repositório no GitHub: `benpoindextter/HEYGenBP-iOS` (privado). Cada push
  em `main` builda o Mac no CI e publica `Video-Falante-Mac.dmg` em
  Releases, em ~15 minutos (ver `.github/workflows/macos.yml`).

O projeto roda e builda em dois lugares, cada um com seu caminho — veja a
seção certa abaixo:

- **Windows** (esta máquina, usada hoje para o dev no dia a dia).
- **macOS** (a máquina de quem for mexer no código por lá, ou do sócio, ou
  o runner `macos-latest` do GitHub Actions).

## Setup no Windows (já verificado nesta máquina em 31/12/2026)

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

Não dá para compilar para macOS aqui (sem SDK/Xcode da Apple); isso só
acontece no CI ou numa máquina Mac de verdade (seção abaixo).

### Por que o script existe (a única parte não óbvia do projeto)

O toolchain `stable-x86_64-pc-windows-gnu` do rustup não vem com a
biblioteca de import de `shlwapi.dll`, que o `egui` (via `rfd`/`winapi`)
precisa no link. A correção tem três peças:

1. `winlibs/libshlwapi.a` — a lib que falta (commitada no repo, não é
   específica de máquina nenhuma).
2. `build.rs` — adiciona `winlibs/` ao caminho de busca do linker (também
   portátil, usa `CARGO_MANIFEST_DIR`; não faz nada num Mac).
3. `.cargo/config.toml` — aponta o `dlltool` certo para o rustc. Essa é a
   única peça com caminho absoluto (`C:\Users\<conta>\.rustup\...`), por
   isso fica de fora do git e é gerada pelo `scripts\setup-windows.ps1`.
   É um bloco `[target.x86_64-pc-windows-gnu]`, então não afeta builds
   para outros alvos (Mac incluído).

Sem rodar o script numa conta/máquina nova, `cargo build` falha no link
por falta do `dlltool` (não por falta do `libshlwapi.a`, que já vem no
repo).

## Setup no macOS

Não precisa de nada parecido com o script do Windows. Num Mac (Apple
Silicon ou Intel, macOS 11+):

1. Instalar o Rust, se não tiver: `curl https://sh.rustup.rs -sSf | sh`
2. Rodar, a partir da pasta do projeto:

   ```bash
   ./build-mac.sh
   ```

Esse script sozinho: adiciona os targets `aarch64-apple-darwin` e
`x86_64-apple-darwin`, compila os dois, junta num binário universal
(`lipo`), monta o `.app` com ícone e `Info.plist`, assina localmente
(`codesign --sign -`, suficiente para rodar no Apple Silicon) e gera
`dist/Video-Falante-Mac.dmg` e `dist/Video-Falante-Mac.zip` — tudo com
ferramentas que já vêm no macOS (sips, iconutil, hdiutil, ditto,
codesign). Nenhuma instalação além do Rust.

Para só compilar e testar sem gerar o `.app`/`.dmg` (ciclo mais rápido):

```bash
cargo run
```

Isso builda pra arquitetura do próprio Mac (sem lipo, sem universal) e
abre a janela direto — bom para iterar no código antes de rodar o
`build-mac.sh` completo.

**Importante**: não li este script num Mac de verdade porque não tenho
um disponível aqui — isto vem de ler o `build-mac.sh` linha a linha, não
de ter rodado. Ele mesmo verifica `uname == Darwin` e para se não for
Mac, e não depende de nada fora do Xcode Command Line Tools (que trazem
`sips`/`iconutil`/`hdiutil`/`codesign`) e do Rust. Se faltar algo na
prática, é provável que seja o Xcode Command Line Tools não instalado
(`xcode-select --install`).

## O que NÃO existe aqui e não precisa existir

- Docker — o app tem UI nativa (egui/Metal/glow), não tem o que ganhar
  containerizando o build local. A reprodutibilidade de cada SO já está
  resolvida do jeito próprio dele: Windows com o script acima, Mac com
  `build-mac.sh` (que não depende de nada além do Rust), e o CI sempre
  na mesma imagem `macos-latest` do GitHub.

## Convenções do repo

- `.gitignore` separa claramente: arquivos de estudo do app original
  (`_evidence_*`, `_tools`), artefatos de build (`target`, `dist`) e
  helpers *desta máquina Windows* (`.cargo`, `ENVIAR-PARA-GITHUB.*`).
  `winlibs/` foi tirado dessa lista porque não é específico de máquina —
  precisa estar versionado para o projeto ser clonável em outro PC/conta
  (ou num Mac, onde ele é simplesmente ignorado pelo `build.rs`).
- Mensagens de commit em português, uma mudança por commit.

## Verificação de runtime (o app não travar por faltar algo no Mac de quem recebe)

Conferido direto no binário publicado em Releases (release `mac-2`,
`Video-Falante-Mac.zip`), com `llvm-objdump --macho` (via `rustup component
add llvm-tools`, que funciona em binário Mach-O mesmo rodando no Windows —
não precisei de um Mac para esta checagem):

- **Universal de verdade**: o Mach-O tem as duas arquiteturas,
  `x86_64` e `arm64` (`--universal-headers` confirma `nfat_arch 2`). Roda
  nativo em Apple Silicon e em Intel, sem Rosetta.
- **`minos 11.0`** (`LC_BUILD_VERSION`): bate com o que o app e o
  `Info.plist` já dizem (macOS 11+).
- **Todas as bibliotecas dinâmicas usadas (`--dylibs-used`) são frameworks
  do próprio sistema** — `Security`, `AppKit`, `Foundation`,
  `CoreFoundation`, `libobjc`, `CoreServices`, `ApplicationServices`,
  `CoreGraphics`, `CoreVideo`, `Carbon`, `QuartzCore`, `Metal`,
  `libiconv`, `ColorSync`, `libSystem.B` — nenhuma delas precisa de
  instalação separada (nada de Homebrew, OpenSSL, GTK etc.). Isso é
  esperado: o Rust estático a maior parte das dependências, e as poucas
  que ficam dinâmicas (TLS via `Security.framework`, UI via
  AppKit/Metal) já vêm em qualquer Mac com macOS 11+.

Conclusão: quem baixar o `.dmg`/`.zip` de Releases e seguir o
"LEIA - Como abrir" (passar pelo aviso do Gatekeeper, já documentado no
README) não deveria travar por dependência faltando — o que falta
resolver, se travar, é outra coisa (permissão, bug no código), não
biblioteca ausente. Se precisar reconferir depois de uma mudança nas
dependências do `Cargo.toml`, repita os dois comandos acima contra o
`.zip` mais novo de Releases.

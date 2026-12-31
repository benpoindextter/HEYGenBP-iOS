# Vídeo Falante — versão para Mac

Foto + áudio → vídeo falante no HeyGen, com fila. Feito para MacBook
(Apple Silicon e Intel, macOS 11 ou mais novo).

## Como usar

1. Clique em **Conectar HeyGen**: o navegador abre para você entrar na sua conta.
   Quando aparecer "HeyGen conectado!", volte para o app.
2. Escolha a **foto** e o **áudio** (ou arraste os dois do Finder para a janela).
   Fotos HEIC do iPhone são convertidas para JPG sozinhas.
3. Escolha **9:16** ou **16:9** e **720p** ou **1080p**.
4. Clique em **Adicionar à fila** (ou ⌘↩). Pode adicionar vários; eles são feitos um de cada vez.
5. Os vídeos prontos vão para **Filmes › HeyGen** (dá para trocar em **Procurar**).
   Clique em **Abrir** para ver o vídeo, ou com o botão direito em **Mostrar no Finder**.

Atalhos: ⌘O escolhe a foto, ⌘⇧O escolhe o áudio, ⌘↩ adiciona à fila.

## Como gerar o app do Mac

Este computador é Windows, então o app do Mac precisa ser montado num Mac:

- **Num Mac:** instale o Rust (https://rustup.rs), abra o Terminal nesta pasta e rode
  `./build-mac.sh`. O app aparece em `dist/Vídeo Falante.app`.
- **Sem Mac à mão:** coloque esta pasta num repositório do GitHub; em **Actions**, rode
  **App para Mac** e baixe o arquivo **Video-Falante-Mac**.

Na primeira vez, o macOS pode avisar que o app não é da App Store: clique com o botão
direito no app, escolha **Abrir** e confirme.

O login fica guardado em `~/Library/Application Support/HeyGenVideoApp/` e o botão
**Sair** o apaga.

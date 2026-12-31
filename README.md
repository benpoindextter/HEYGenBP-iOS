# Vídeo Falante — versão para Mac

Foto + áudio → vídeo falante no HeyGen, com fila. Feito para MacBook
(Apple Silicon e Intel, macOS 11 ou mais novo).

## Instalar

1. Na página deste projeto no GitHub, clique em **Releases** (à direita) e baixe
   **Video-Falante-Mac.dmg** da versão mais nova.
2. Abra o arquivo e arraste **Vídeo Falante** para **Aplicativos**.
3. Na primeira vez o Mac avisa que não conseguiu verificar o app (ele não vem da App Store):
   - **macOS 15 ou mais novo:** clique em **OK**, abra **Ajustes do Sistema → Privacidade e
     Segurança**, role até o fim e clique em **Abrir Mesmo Assim**; confirme com sua senha.
   - **macOS 14 ou mais antigo:** clique com o botão direito no app, escolha **Abrir** e
     confirme.

## Mandar para outra pessoa (sócio, equipe)

O projeto no GitHub é privado, então quem não tem acesso a ele não consegue baixar por lá.
O jeito mais simples: baixe o **Video-Falante-Mac.dmg** em **Releases** e envie o arquivo
por WhatsApp, e-mail, Google Drive ou AirDrop. Dentro dele vai o guia
**"LEIA - Como abrir"** com os mesmos passos acima. Cada pessoa conecta a própria conta do
HeyGen no app (o login fica só no Mac de quem entrou).

## Usar

1. Clique em **Conectar HeyGen**: o navegador abre para você entrar na sua conta.
   Quando aparecer "HeyGen conectado!", volte para o app.
2. Escolha a **foto** e o **áudio** (ou arraste os dois do Finder para a janela).
   Fotos HEIC do iPhone são convertidas para JPG sozinhas.
3. Escolha **9:16** ou **16:9** e **720p** ou **1080p**.
4. Clique em **Adicionar à fila** (ou ⌘↩). Pode adicionar vários; eles são feitos um de cada vez.
5. Os vídeos prontos vão para **Filmes › HeyGen** (dá para trocar em **Procurar**).
   Clique em **Abrir** para ver o vídeo, ou com o botão direito em **Mostrar no Finder**.

Atalhos: ⌘O escolhe a foto, ⌘⇧O escolhe o áudio, ⌘↩ adiciona à fila.

## Se algo falhar

Clique em **Copiar relatório** (embaixo, à esquerda) e cole na conversa (⌘V). O relatório
mostra cada passo que o app deu (login, envio, criação do vídeo) e nunca inclui senhas
nem tokens. Ele também fica salvo em
`~/Library/Application Support/HeyGenVideoApp/diagnostico.log` — útil se o app fechar sozinho.

O número da versão aparece no topo da janela ("versão para Mac · nº 3").

## Como o app do Mac é montado

Cada mudança enviada para o GitHub monta o app de novo nos Macs do próprio GitHub
(**Actions → App para Mac**) e publica uma versão nova em **Releases**.
Num Mac com Rust instalado (https://rustup.rs) também dá para montar à mão:
`./build-mac.sh` (o app aparece em `dist/`).

O login fica guardado em `~/Library/Application Support/HeyGenVideoApp/` e o botão
**Sair** o apaga.

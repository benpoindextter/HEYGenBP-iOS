# How the original works (rules sheet)

The original is a Python 3.12 program packed with PyInstaller. Its three modules
(`app.py`, `pipeline.py`, `heygen_mcp.py`) were read as bytecode. Sources below give
the module, function and source line from the bytecode.

Evidence: ev_48327eb7… (app.py), ev_75a9a63a… (pipeline.py), ev_4d7f02ec… (heygen_mcp.py);
re-read 2026-12-31: ev_563258fb… (pipeline.pyc code objects), ev_025794d2… (heygen_mcp.pyc code objects),
ev_a406ac58… (packed file list: entry script `app`, PYZ with 1659 modules, Python 3.12).

## Native program (decompiled with Ghidra and the built-in lifter)

The .exe itself holds none of the app's text: a search of its strings for
`heygen|mcp|41765|oauth|token_cache|Adicionar|fila` finds nothing but the Windows
import `GetOEMCP` (ev_a08278e2…). Its 960 functions are the PyInstaller loader
(ev_1c7b357c…, ev_17812af9… strings and references). Each function below was read with
Ghidra (`native_function_pseudocode`); the Ghidra name is in brackets.

| Function | What it does (from the pseudo-C) | Evidence |
|---|---|---|
| `0x1400019a0` [FUN_140001940] | Opens its own file, finds the archive cookie, reads **0x58 = 88 bytes** of it, byte-swaps 4 big-endian fields (archive length, TOC offset, TOC length, Python version), loads the TOC and byte-swaps 4 fields of every entry. Entry kind at byte 0x11: `'Z'`, `'b'`, `'d'`, `'n'`, `'x'` mean "must be unpacked to a folder"; `'l'` is the splash screen. Errors: "Failed to seek to cookie position!", "Failed to read cookie!", "Could not read full TOC!" | ev_9fa24b8a… |
| `0x140004d07` [FUN_140004c70] | Start-up: loads the archive (or side-loads `<exe>.pkg`), reads `PYINSTALLER_SUPPRESS_SPLASH_SCREEN`, `PYINSTALLER_RESET_ENVIRONMENT`, `_PYI_ARCHIVE_FILE`, `_PYI_PARENT_PROCESS_LEVEL` (0 → 1 → 2), the `'o'` runtime options (`pyi-python-flag`, `pyi-runtime-tmpdir`, `pyi-contents-directory` = `_internal`, `pyi-disable-windowed-traceback`), makes a private temporary folder when needed, preloads `VCRUNTIME140.dll` / `VCRUNTIME140_1.dll`, sets the DLL folder, optional splash, then runs Python (`FUN_140004810`) and cleans up its temporary folder | ev_892150ce… |
| `0x140007650` [FUN_140007650] | Sets `sys._MEIPASS` to the app folder and imports every TOC entry of kind `'m'`/`'M'` (the loader's own modules) before the scripts | ev_99528214… |
| `0x1400077e0` [FUN_1400077e0] | Finds the TOC entry of kind `'z'` (the PYZ with the 1659 Python modules, including `pipeline` and `heygen_mcp`) and stores `"<archive>?<offset>"` in `sys._pyinstaller_pyz`; "PYZ archive entry not found in the TOC!" otherwise | ev_79eb9ef1… |
| `0x140004523` [FUN_140004480] | For every TOC entry of kind `'s'` in order: sets `__file__` to `<home>\<name>.py`, unmarshals the code object, stores it as `_pyi_main_co` and runs it in `__main__` (the last script is `app`). If the script stops on an error, it formats the traceback (unless `pyi-disable-windowed-traceback`) and calls the crash window | ev_c4bff7e7… |
| `0x1400038d0` [FUN_1400038d0] | Crash window: a dialog **200 × 150** dialog units titled **"Unhandled exception in script"** | ev_e5b79e3c… |
| `0x140003230` [FUN_140003230] | Fills that dialog: an icon, the line **"Failed to execute script '%ls' due to unhandled exception: %ls"**, the traceback in a read-only scrolling text box and a **Close** button | ev_2b6cbeb4… |

What the rebuild takes from this:
- The app's logic is the Python script `app` and the modules in the PYZ, so every value below comes
  from their bytecode. A Rust program needs no unpacking, cookie, TOC or temporary folder.
- **Crash window** (`src/diag.rs`, panic hook): an error that ends the program (one on the main
  thread) shows a system error box titled "O Vídeo Falante parou por um erro inesperado", with the
  error detail (first 1000 characters, links and tokens hidden), where the report is, and an OK
  button; then the app closes, like `0x1400038d0` / `0x140003230`. An error in the queue's worker
  thread doesn't end the program (as with Python threads), so it only goes to the report. Check runs
  (`--screenshot`) never show it. The same box appears if the window can't open at all.

## Window (app.py `App.__init__`, line 42)

| Rule | Value | Source |
|---|---|---|
| Start size | 660 × 820 | `geometry("660x820")` l.42 |
| Minimum size | 600 × 720 | `minsize(600, 720)` l.42 |
| Background | `#0a0a0a` | `configure(fg_color=…)` l.42 |
| Theme | dark | module l.38 `set_appearance_mode("dark")` |
| UI queue drain | every 100 ms (first after start), then every 120 ms | `after(100)` l.42, `_drain_queue` l.343 `after(120)` |
| Default aspect | 9:16 | l.60 |
| Default quality | 1080p | l.61 |
| Default output folder | `~/Videos/HeyGen` | l.62 (`Path.home()/"Videos"/"HeyGen"`) |

Mac version: the output folder defaults to `~/Movies/HeyGen` on macOS (the Mac's
own videos folder) and stays `~/Videos/HeyGen` elsewhere.

## Colours (app.py module, lines 28-33)

| Name | Value |
|---|---|
| ACCENT | `#cc1122` |
| ACCENT_HOVER | `#a50e1c` |
| GOLD | `#d4af37` |
| OK_GREEN (really gold) | `#d4af37` |
| ERR_RED | `#ff5a5a` |
| MUTED | `#9a9a9a` |
| Card | `#161213` (radius 14 for connection bar, 10 for cards) |
| Queue background | `#0d0b0b` (radius 12) |
| Job row | `#1c1717` (radius 10) |
| Neutral button | `#2a2020` / hover `#3a2a2a` |
| Logout button | `#2a1416` / hover `#3a1c20` |
| Open button | `#8a6d1f` / hover `#a5842a` |
| Light text | `#e8e8e8` |

## Layout (app.py `_build` l.76, `_file_card` l.168, `_build_conn_bar` l.184)

Top to bottom, horizontal padding 26 unless noted:
1. Header: title (24 bold), subtitle "Foto + áudio → vídeo falante · com fila" (12, muted), credit line (11 bold, gold).
2. Connection bar (card, radius 14): dot ● (16) red/gold, status text (12, `#e8e8e8`), buttons on the right "Conectar HeyGen" (140×28) and "Sair" (60×28, disabled when logged out).
3. Photo card (radius 10): icon 🖼️ (22), title "Foto do avatar" (13 bold), value "Nenhuma foto" (12 muted → white file name), "Escolher" button (88 wide).
4. Audio card: icon 🔊, "Áudio (ElevenLabs / MiniMax)", "Nenhum áudio".
5. Row "Proporção" (13 bold, 90 wide) + segmented 9:16 | 16:9 (selected = ACCENT) + hint (11 muted) "9:16 vertical (Reels/TikTok) · 16:9 horizontal (YouTube)".
6. Row "Qualidade" + segmented 720p | 1080p + hint "1080p = melhor qualidade (usa mais crédito)".
7. Big button "➕  Adicionar à fila": height 46, font 16 bold, ACCENT, radius 10, padding 16.
8. Destination card: "💾 Salvar em:" (12 bold) + folder (12 gold) + "Procurar" (96 wide).
9. "Fila" (15 bold) + count on the right "0 na fila" (12 muted).
10. Scrollable queue (`#0d0b0b`, radius 12, fills remaining height). Empty text:
    "A fila está vazia.\nSelecione foto + áudio e clique em Adicionar."
11. Footer: "📂 Abrir pasta dos vídeos" (height 32) on the left, status text (11 muted) on the right, starts "Pronto.".

Job row (`_add_job_row` l.258): "#N" (13 bold, ACCENT), "foto  +  áudio  ·  9:16 · 1080p" (11, `#e8e8e8`),
status line (12, muted) starting "⏳ Na fila"; "Abrir" (64×26, gold) appears when done.

## Behaviour (app.py)

- `_on_add` l.230: needs photo and audio → else status "Selecione foto e áudio primeiro." (red);
  needs a saved login → else "Conecte no HeyGen antes (botão Conectar)." (red).
  Then job counter +1, job row added, job queued, photo/audio cleared back to "Nenhuma foto"/"Nenhum áudio",
  status "Job #N adicionado à fila." (gold).
- `_worker` l.280: one background worker takes jobs in order; first message "Iniciando...";
  progress lines show as "⚙️ <message>" (muted); done → "✅ Pronto — heygen_<id>.mp4" (gold) and the
  Abrir button; error → "❌ <message>" (red).
- `_drain_queue` l.355/l.361 → `_job_status` l.365-368: progress ("⚙️ " + text) and error ("❌ " + text)
  lines are cut to their first **120 characters**, prefix included (`text[:120]`). The "✅ Pronto" line
  (`_job_done` l.370) isn't cut. Rebuild: `JOB_STATUS_MAX_CHARS = 120`; the full text stays in the report.
- `_update_queue_count` l.380: count = jobs whose status has neither "Pronto" nor "❌"; text "<n> na fila/processando".
- `_refresh_conn_state` l.299: logged in → gold dot, "Conectado (clique em Conectar p/ ver a conta)", Sair enabled;
  else red dot, "Não conectado — clique em Conectar", Sair disabled.
- `_on_connect` l.309: button disabled "Conectando...", label "Abrindo navegador para login...", then
  connect + get_current_user in background; success `_conn_ok` l.328 → "Conectado: <email or 'conta HeyGen'>  ·  plano <plan>",
  button becomes "Trocar conta"; failure `_conn_err` l.337 → "Falha ao conectar: <error>", button back to "Conectar HeyGen".
- `_on_logout` l.323: deletes the saved login, label "Desconectado. Conecte para trocar de conta."
- `_open_file` / `_open_out` l.390/398: open with the system (`open` on macOS); the output folder is created first.

## HeyGen connection (heygen_mcp.py)

| Rule | Value | Source |
|---|---|---|
| MCP server | `https://mcp.heygen.com/mcp/v1/` (Streamable HTTP) | module l.37 `SERVER_URL` |
| Login callback port | 41765 | module l.38 `REDIRECT_PORT` |
| Redirect URI | `http://localhost:41765/callback` | module l.39 |
| Wait for browser login | 300 s | `_CallbackCatcher.wait(timeout=300)` l.146 |
| Client registration | name "HeyGen Video App", grant types authorization_code + refresh_token, response type code, token auth none | `build_provider` l.156 |
| Saved login | `token_cache.json` with `tokens` and `client_info` in the app data folder (`%LOCALAPPDATA%\HeyGenVideoApp`, overridable with `HEYGEN_APP_DIR`) | module l.40-50, `FileTokenStorage` l.69 |
| "Logged in" | the token file exists | `has_token` l.53 |
| Callback pages | green "HeyGen conectado!" / red "Erro no login" on `#0b0b0f` | `do_GET` l.117 |

Discovery documents fetched live on 2026-12-31 (public, no login): the MCP server answers 401 with
`resource_metadata="https://mcp.heygen.com/.well-known/oauth-protected-resource/mcp/v1"`; that names
resource `https://mcp.heygen.com/mcp/v1`, authorization server `https://api2.heygen.com`, scopes
`openid profile email`. The authorization server lists authorize `/v1/oauth/authorize`, token
`/v1/oauth/token`, register `/v1/oauth/register`, PKCE `S256`, resource indicators supported.
The rebuild discovers these at run time and falls back to these values.

Mac version: the saved login lives in `~/Library/Application Support/HeyGenVideoApp/token_cache.json`.

## Video pipeline (pipeline.py)

1. `_upload_asset` l.158, for the photo then the audio: progress "Subindo foto (<name>, <size//1024> KB)...";
   tool `create_asset_upload {filename, contentType, sizeBytes}` → `asset_id`, `upload_url`, `upload_headers`
   (default `{content-type: <type>}`); HTTP PUT of the raw file with those headers + Content-Length, timeout 300 s;
   status must be 200/201/204 else "upload S3 do <label> falhou (HTTP <n>)"; tool `complete_asset_upload {assetId}` → `url`;
   progress "Foto enviado ✓" / "Áudio enviado ✓".
2. `_run` l.195: payload `{image: {type:"url", url} or {type:"asset_id", asset_id}, resolution, aspectRatio,
   title: "<photo stem> + <audio stem>", audioUrl or audioAssetId}`; progress "Criando o vídeo no HeyGen...";
   tool `create_video_from_image` → `video_id` (or `id`), else "não veio video_id: …";
   progress "Vídeo em processamento (id <id>). Aguardando...".
3. `_poll` l.228: tool `get_video {videoId}`; first wait 6 s, then +2 s each round up to 20 s; total limit 1800 s
   ("tempo esgotado esperando o vídeo"); shows "Status: <status>" when it changes; done when a `video_url` is present and
   status is completed/success/done/ready/empty; failed/error → "HeyGen falhou: <error.message>".
4. `_download` l.249: creates the folder, file `heygen_<video_id>.mp4`, progress "Baixando o MP4...", timeout 600 s,
   64 KiB chunks.
- `_find` l.138: replies are searched recursively for the first key matching snake_case or camelCase.
- `_extract` l.95: an MCP `isError` reply, or a body with `error`/`error_code`, becomes an error with its `message`
  (fallback "erro da API HeyGen"); `data`/`result`/`response` wrappers are unwrapped (`_unwrap` l.120).
- `_whoami` l.269: tool `get_current_user {}` → email, first_name, plan.
- Accepted types (`_validate_formats` l.64, defined but never called in the original): images png/jpeg/webp;
  audio flac/wav/aac/mp4(m4a)/ogg/mpeg(mp3). File dialogs filter png jpg jpeg webp and mp3 wav m4a aac (app.py l.34-35).

## Mac additions (not in the original)

- The format check runs before uploading. On macOS, HEIC/HEIF photos (iPhone/Mac default) are converted to JPG with
  the system's `sips` tool instead of being refused; elsewhere they get the original's message.
- Photo and audio files can be dragged onto the window.
- `⌘O` picks a photo, `⌘⇧O` an audio file, `⌘↩` adds to the queue (Ctrl on other systems).
- Built as a universal app (Apple Silicon + Intel) with the included Mac build script; GitHub Actions
  (`.github/workflows/macos.yml`) builds it on every push to `main`, numbers it with the run number (shown as
  "versão para Mac · nº N") and publishes `Video-Falante-Mac.dmg` / `.zip` as a release `mac-N`.
- "Copiar relatório" (footer): copies an activity report (version, macOS version, each login / HeyGen / job step,
  the first 600 characters of each tool reply, errors). Query strings of links and anything after "Bearer " are cut;
  login codes and tokens are never noted. The last 400 lines stay in memory and in
  `<login folder>/diagnostico.log` (not written in `--screenshot` check runs). Errors set the footer to a hint
  pointing at the button. A window that can't open shows a system alert (macOS) with the error.

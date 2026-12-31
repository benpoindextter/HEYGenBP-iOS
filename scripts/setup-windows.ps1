# Regenerates .cargo/config.toml for THIS machine's rustup install.
#
# Why this exists: rustup's stable-x86_64-pc-windows-gnu toolchain ships
# without an import library for shlwapi.dll, which egui (via rfd/winapi)
# needs at link time. The fix has two parts:
#   - winlibs/libshlwapi.a  (the missing import library; committed to the repo)
#   - build.rs              (adds winlibs/ to the linker search path)
# The one part that cannot travel with the repo is the absolute path to
# dlltool.exe inside this Windows account's own .rustup folder (Cargo's
# config.toml cannot expand %USERPROFILE% on its own). This script writes
# that one path, for whoever runs it, into .cargo/config.toml, which stays
# out of git on purpose (see .gitignore).
#
# Run once per machine/account, before the first "cargo build":
#   powershell -File scripts/setup-windows.ps1

$ErrorActionPreference = "Stop"

$dlltool = Join-Path $env:USERPROFILE ".rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\dlltool.exe"

if (-not (Test-Path $dlltool)) {
    Write-Error "dlltool.exe nao encontrado em: $dlltool`nInstale o toolchain: rustup toolchain install stable-x86_64-pc-windows-gnu"
    exit 1
}

if (-not (Test-Path "winlibs\libshlwapi.a")) {
    Write-Error "winlibs\libshlwapi.a nao encontrado. Esse arquivo devia ter vindo com o repositorio."
    exit 1
}

New-Item -ItemType Directory -Force -Path ".cargo" | Out-Null

$escaped = $dlltool.Replace("\", "\\")
$lines = @(
    "# Gerado por scripts/setup-windows.ps1 para a conta $env:USERNAME.",
    "# Nao versionar: o caminho e especifico desta maquina. Rode o script de novo",
    "# se mudar de conta, de PC, ou reinstalar o Rust.",
    "[target.x86_64-pc-windows-gnu]",
    "rustflags = [`"-C`", `"dlltool=$escaped`"]"
)
$lines | Set-Content -Path ".cargo\config.toml" -Encoding utf8

Write-Host "OK: .cargo\config.toml gerado para $env:USERNAME"
Write-Host "    dlltool -> $dlltool"
Write-Host "Agora rode: cargo build"

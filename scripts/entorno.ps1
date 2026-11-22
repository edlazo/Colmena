# Activa en esta terminal el Node, Rust, gh, CMake, NASM y libclang del proyecto, que viven en `.herramientas/`
# en lugar de instalarse en la PC. Se usa con un punto adelante: `. .\scripts\entorno.ps1`
$herramientas = Join-Path (Split-Path $PSScriptRoot -Parent) '.herramientas'
if (-not (Test-Path $herramientas)) { throw "No está ${herramientas}: ver la sección Migración a Rust del README" }

$env:RUSTUP_HOME = Join-Path $herramientas 'rustup'
$env:CARGO_HOME = Join-Path $herramientas 'cargo'
# Solo `libclang.dll` de LLVM: la usa bindgen al compilar BoringSSL para wreq.
$env:LIBCLANG_PATH = Join-Path $herramientas 'llvm\bin'
$env:Path = @(
  (Join-Path $herramientas 'node'),
  (Join-Path $herramientas 'cargo\bin'),
  (Join-Path $herramientas 'gh\bin'),
  (Join-Path $herramientas 'cmake\bin'),
  (Join-Path $herramientas 'nasm'),
  $env:Path
) -join ';'

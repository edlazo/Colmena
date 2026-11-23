# Activa en esta terminal el Node, Rust y gh del proyecto, que viven en `.herramientas/`
# en lugar de instalarse en la PC. Se usa con un punto adelante: `. .\scripts\entorno.ps1`
$herramientas = Join-Path (Split-Path $PSScriptRoot -Parent) '.herramientas'
if (-not (Test-Path $herramientas)) { throw "No está ${herramientas}: ver la sección Migración a Rust del README" }

$env:RUSTUP_HOME = Join-Path $herramientas 'rustup'
$env:CARGO_HOME = Join-Path $herramientas 'cargo'
$env:Path = @(
  (Join-Path $herramientas 'node'),
  (Join-Path $herramientas 'cargo\bin'),
  (Join-Path $herramientas 'gh\bin'),
  $env:Path
) -join ';'

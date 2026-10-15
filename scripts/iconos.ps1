# Genera los íconos de Colmena en resources/: el de la app y las variantes del ícono junto al
# reloj (normal, sincronizando, en pausa, detenida y con error), en 16 y 32 px.
# Uso, desde la carpeta del proyecto: powershell -ExecutionPolicy Bypass -File scripts/iconos.ps1
Add-Type -AssemblyName System.Drawing

$out = Join-Path $PSScriptRoot '..\resources'

function Hex([single]$cx, [single]$cy, [single]$h) {
  # Hexágono con un vértice arriba: alto $h, ancho $h * 0.866.
  $w = $h * 0.866
  $pts = @(
    (New-Object System.Drawing.PointF($cx, ($cy - $h / 2))),
    (New-Object System.Drawing.PointF(($cx + $w / 2), ($cy - $h / 4))),
    (New-Object System.Drawing.PointF(($cx + $w / 2), ($cy + $h / 4))),
    (New-Object System.Drawing.PointF($cx, ($cy + $h / 2))),
    (New-Object System.Drawing.PointF(($cx - $w / 2), ($cy + $h / 4))),
    (New-Object System.Drawing.PointF(($cx - $w / 2), ($cy - $h / 4)))
  )
  return [System.Drawing.PointF[]]$pts
}

function Color([string]$hex) { return [System.Drawing.ColorTranslator]::FromHtml($hex) }

function Draw([int]$size, [string]$kind, [string]$file) {
  $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.Clear([System.Drawing.Color]::Transparent)
  $s = [single]$size
  $c = $s / 2
  # Todas las variantes son el logo: una celda de miel con el centro vacío, de la mitad del alto.
  # El color del anillo y lo que hay adentro dicen el estado.
  $ring = switch ($kind) { 'pausa' { '#5E7A70' } 'frenada' { '#E53935' } default { '#F2B01E' } }
  $g.FillPolygon((New-Object System.Drawing.SolidBrush(Color $ring)), (Hex $c $c ($s * 0.98)))
  $g.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
  $g.FillPolygon((New-Object System.Drawing.SolidBrush([System.Drawing.Color]::Transparent)), (Hex $c $c ($s * 0.49)))
  $g.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceOver

  switch ($kind) {
    'sincronizando' {
      # El centro se llena de verde mientras lee MIeL.
      $g.FillPolygon((New-Object System.Drawing.SolidBrush(Color '#009674')), (Hex $c $c ($s * 0.49)))
    }
    'error' {
      $r = $s * 0.27
      $bx = $s - 2 * $r - $s * 0.01; $by = $s - 2 * $r - $s * 0.01
      $g.FillEllipse((New-Object System.Drawing.SolidBrush(Color '#E53935')), $bx, $by, (2 * $r), (2 * $r))
      $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
      $g.FillRectangle($white, ($bx + $r - $s * 0.035), ($by + $r * 0.45), ($s * 0.07), ($r * 0.8))
      $g.FillEllipse($white, ($bx + $r - $s * 0.045), ($by + $r * 1.38), ($s * 0.09), ($s * 0.09))
    }
  }

  $g.Dispose()
  $bmp.Save((Join-Path $out $file), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}

foreach ($kind in 'normal', 'sincronizando', 'pausa', 'frenada', 'error') {
  $name = if ($kind -eq 'normal') { 'bandeja' } else { "bandeja-$kind" }
  Draw 16 $kind "$name.png"
  Draw 32 $kind "$name@2x.png"
}
Draw 256 'app' 'icono.png'

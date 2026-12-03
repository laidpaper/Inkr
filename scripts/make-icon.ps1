# Draws the app icon (a paper "I" on the Paper & Ink accent) and writes assets\inkr.ico with the
# sizes Windows asks for, plus a large preview as assets\inkr.png. Run it again after changing the
# drawing:  powershell -ExecutionPolicy Bypass -File scripts\make-icon.ps1
$Repo = Split-Path -Parent $PSScriptRoot
Add-Type -AssemblyName System.Drawing

function Draw($size) {
  $bitmap = New-Object System.Drawing.Bitmap $size, $size
  $g = [System.Drawing.Graphics]::FromImage($bitmap)
  $g.SmoothingMode = "AntiAlias"
  $g.Clear([System.Drawing.Color]::Transparent)
  # A rounded square in the accent color.
  $r = [single]($size * 0.22); $d = 2 * $r; $w = [single]($size - 1)
  $path = New-Object System.Drawing.Drawing2D.GraphicsPath
  $path.AddArc(0, 0, $d, $d, 180, 90); $path.AddArc($w - $d, 0, $d, $d, 270, 90)
  $path.AddArc($w - $d, $w - $d, $d, $d, 0, 90); $path.AddArc(0, $w - $d, $d, $d, 90, 90)
  $path.CloseFigure()
  $accent = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0x1F, 0x6B, 0x4A))
  $g.FillPath($accent, $path)
  # The serif capital I, built from three bars so that it stays crisp when small.
  $paper = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0xF7, 0xF4, 0xED))
  function Bar($x, $y, $bw, $bh) { $g.FillRectangle($paper, [single]($x * $size), [single]($y * $size), [single]($bw * $size), [single]($bh * $size)) }
  Bar 0.31 0.22 0.38 0.095
  Bar 0.435 0.22 0.13 0.56
  Bar 0.31 0.685 0.38 0.095
  $g.Dispose()
  return $bitmap
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($size in $sizes) {
  $bitmap = Draw $size
  $stream = New-Object System.IO.MemoryStream
  $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
  if ($size -eq 256) { $bitmap.Save((Join-Path $Repo "assets\inkr.png"), [System.Drawing.Imaging.ImageFormat]::Png) }
  $bitmap.Dispose()
  , $stream.ToArray()
}

# The .ico container: a directory of entries, then the images (PNG, which Windows reads).
$out = New-Object System.IO.MemoryStream
$writer = New-Object System.IO.BinaryWriter $out
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $size = $sizes[$i]; $bytes = $images[$i]
  $writer.Write([byte]($size % 256)); $writer.Write([byte]($size % 256)); $writer.Write([byte]0); $writer.Write([byte]0)
  $writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]$bytes.Length); $writer.Write([uint32]$offset)
  $offset += $bytes.Length
}
foreach ($bytes in $images) { $writer.Write([byte[]]$bytes) }
$writer.Flush()
$target = Join-Path $Repo "assets\inkr.ico"
[System.IO.File]::WriteAllBytes($target, $out.ToArray())
"wrote $target ($($out.Length) bytes)"

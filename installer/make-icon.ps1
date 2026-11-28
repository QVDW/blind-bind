# Build a multi-resolution .ico from assets/logo.png.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$Root = Split-Path -Parent $PSScriptRoot
$Source = Join-Path $Root "assets\logo.png"
$Dest = Join-Path $Root "assets\blind-bind.ico"
if (-not (Test-Path $Source)) {
    throw "Missing logo: $Source"
}

$sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
$src = [System.Drawing.Image]::FromFile($Source)
$pngs = New-Object System.Collections.Generic.List[byte[]]
try {
    foreach ($size in $sizes) {
        $bmp = New-Object System.Drawing.Bitmap $size, $size
        $graphics = [System.Drawing.Graphics]::FromImage($bmp)
        try {
            $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
            $graphics.Clear([System.Drawing.Color]::Transparent)
            $graphics.DrawImage($src, 0, 0, $size, $size)
        } finally {
            $graphics.Dispose()
        }
        $stream = New-Object System.IO.MemoryStream
        try {
            $bmp.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
            $pngs.Add($stream.ToArray())
        } finally {
            $stream.Dispose()
            $bmp.Dispose()
        }
    }
} finally {
    $src.Dispose()
}

$file = [System.IO.File]::Create($Dest)
$writer = New-Object System.IO.BinaryWriter $file
try {
    $writer.Write([BitConverter]::GetBytes([uint16]0))
    $writer.Write([BitConverter]::GetBytes([uint16]1))
    $writer.Write([BitConverter]::GetBytes([uint16]$pngs.Count))
    $offset = 6 + (16 * $pngs.Count)
    for ($i = 0; $i -lt $pngs.Count; $i++) {
        $size = $sizes[$i]
        $dim = if ($size -ge 256) { 0 } else { $size }
        $writer.Write([byte]$dim)
        $writer.Write([byte]$dim)
        $writer.Write([byte]0)
        $writer.Write([byte]0)
        $writer.Write([BitConverter]::GetBytes([uint16]1))
        $writer.Write([BitConverter]::GetBytes([uint16]32))
        $writer.Write([BitConverter]::GetBytes([uint32]$pngs[$i].Length))
        $writer.Write([BitConverter]::GetBytes([uint32]$offset))
        $offset += $pngs[$i].Length
    }
    foreach ($png in $pngs) {
        $writer.Write($png)
    }
} finally {
    $writer.Dispose()
    $file.Dispose()
}

Write-Host "Wrote $Dest"

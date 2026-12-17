# Gera assets/chilichippers.ico a partir do SVG do logo, sem ferramenta externa.
# Suporta só o subconjunto de SVG que o logo usa: <g fill>, <rect rx>, <path> com M H V Q C Z absolutos.
# Uso: powershell -NoProfile -ExecutionPolicy Bypass -File assets\make-icon.ps1
param(
    [string]$Svg = (Join-Path $PSScriptRoot '..\logos\logo-4-pimenta-chip-v2.svg'),
    [string]$Out = (Join-Path $PSScriptRoot 'chilichippers.ico'),
    [int[]]$Sizes = @(16, 20, 24, 32, 48, 64, 256)
)
Add-Type -AssemblyName System.Drawing

function ConvertTo-Path([string]$d) {
    $gp = New-Object Drawing.Drawing2D.GraphicsPath
    $t = @([regex]::Matches($d, '[MHVQCZ]|-?\d+(?:\.\d+)?') | ForEach-Object { $_.Value })
    $i = 0; $x = 0.0; $y = 0.0
    function Next { [float]$t[$script:i++] }
    $script:i = 0
    while ($script:i -lt $t.Count) {
        switch -CaseSensitive ($t[$script:i++]) {
            'M' { $gp.StartFigure(); $x = Next; $y = Next }
            'H' { $nx = Next; $gp.AddLine($x, $y, $nx, $y); $x = $nx }
            'V' { $ny = Next; $gp.AddLine($x, $y, $x, $ny); $y = $ny }
            'Q' {
                $qx = Next; $qy = Next; $nx = Next; $ny = Next
                $gp.AddBezier($x, $y, $x + 2 * ($qx - $x) / 3, $y + 2 * ($qy - $y) / 3,
                    $nx + 2 * ($qx - $nx) / 3, $ny + 2 * ($qy - $ny) / 3, $nx, $ny)
                $x = $nx; $y = $ny
            }
            'C' {
                $a = Next; $b = Next; $c = Next; $e = Next; $nx = Next; $ny = Next
                $gp.AddBezier($x, $y, $a, $b, $c, $e, $nx, $ny); $x = $nx; $y = $ny
            }
            'Z' { $gp.CloseFigure() }
        }
    }
    , $gp
}

function ConvertTo-RoundedRect($n) {
    $x = [float]$n.x; $y = [float]$n.y; $w = [float]$n.width; $h = [float]$n.height
    $r = if ($n.rx) { 2 * [float]$n.rx } else { 0 }
    $gp = New-Object Drawing.Drawing2D.GraphicsPath
    if ($r -le 0) { $gp.AddRectangle((New-Object Drawing.RectangleF $x, $y, $w, $h)); return , $gp }
    $gp.AddArc($x, $y, $r, $r, 180, 90)
    $gp.AddArc($x + $w - $r, $y, $r, $r, 270, 90)
    $gp.AddArc($x + $w - $r, $y + $h - $r, $r, $r, 0, 90)
    $gp.AddArc($x, $y + $h - $r, $r, $r, 90, 90)
    $gp.CloseFigure()
    , $gp
}

function Draw-Node($g, $n, [string]$inheritedFill) {
    $fill = if ($n.fill) { $n.fill } else { $inheritedFill }
    switch ($n.LocalName) {
        'g' { foreach ($c in $n.ChildNodes) { Draw-Node $g $c $fill } }
        'rect' { $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($fill))), (ConvertTo-RoundedRect $n)) }
        'path' {
            $gp = ConvertTo-Path $n.d
            if ($fill -and $fill -ne 'none') {
                $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($fill))), $gp)
            }
            if ($n.stroke) {
                $pen = New-Object Drawing.Pen ([Drawing.ColorTranslator]::FromHtml($n.stroke)), ([float]$n.'stroke-width')
                if ($n.'stroke-linecap' -eq 'round') { $pen.StartCap = 'Round'; $pen.EndCap = 'Round' }
                $g.DrawPath($pen, $gp)
            }
        }
    }
}

$doc = [xml](Get-Content -Raw -Encoding UTF8 $Svg)
$box = $doc.DocumentElement.viewBox -split '\s+' | ForEach-Object { [float]$_ }

$images = foreach ($size in $Sizes) {
    $bmp = New-Object Drawing.Bitmap $size, $size, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size / $box[2], $size / $box[3])
    $g.TranslateTransform(-$box[0], -$box[1])
    foreach ($c in $doc.DocumentElement.ChildNodes) { Draw-Node $g $c '' }
    $g.Dispose()
    $ms = New-Object IO.MemoryStream
    $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    [pscustomobject]@{ Size = $size; Png = $ms.ToArray() }
}

$fs = [IO.File]::Create($Out)
$bw = New-Object IO.BinaryWriter $fs
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $bw.Write([byte]($img.Size % 256)); $bw.Write([byte]($img.Size % 256))
    $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([uint16]1); $bw.Write([uint16]32)
    $bw.Write([uint32]$img.Png.Length); $bw.Write([uint32]$offset)
    $offset += $img.Png.Length
}
foreach ($img in $images) { $bw.Write($img.Png) }
$bw.Dispose()
"{0}: {1} tamanhos, {2} bytes" -f $Out, $images.Count, (Get-Item $Out).Length

# Design the Message bubble at 24x24; fit each DPI frame to whole pixels.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$sizes = @(16,20,24,32,40,48,64)
foreach ($tone in @('black','white')) {
    $images = @()
    $brush = [Drawing.SolidBrush]::new($(if ($tone -eq 'black') { [Drawing.Color]::Black } else { [Drawing.Color]::White }))
    try {
        foreach ($size in $sizes) {
            $path = [Drawing.Drawing2D.GraphicsPath]::new()
            $bitmap = [Drawing.Bitmap]::new($size,$size)
            $samples = [Drawing.Bitmap]::new(($size*8),($size*8))
            $graphics = [Drawing.Graphics]::FromImage($samples)
            $stream = [IO.MemoryStream]::new()
            try {
                $scale = $size/24
                $inset = [int][Math]::Floor(1.5*$scale)
                $diameter = $size-2*$inset
                $stroke = [int][Math]::Round(3*$scale)
                $textWidth = [int][Math]::Round(9*$scale)
                $textLeft = [int][Math]::Round(($size-$textWidth)/2)
                $textTop = [int][Math]::Round(8*$scale)
                $secondTop = $size-$textTop-$stroke
                $secondWidth = [int][Math]::Round(6*$scale)
                $secondLeft = [int][Math]::Round(($size-$secondWidth)/2)
                # A broad junction makes the short tail read as a triangle instead of a thorn.
                $path.AddArc($inset,$inset,$diameter,$diameter,160,310)
                $path.AddLine($path.GetLastPoint(),[Drawing.PointF]::new((2*$scale),($size-2*$scale)))
                $path.CloseFigure()
                $path.StartFigure()
                $path.AddArc(($inset+$stroke),($inset+$stroke),($diameter-2*$stroke),($diameter-2*$stroke),160,310)
                $path.AddLine($path.GetLastPoint(),[Drawing.PointF]::new((5*$scale),($size-5*$scale)))
                $path.CloseFigure()
                $graphics.ScaleTransform(8,8)
                $graphics.SmoothingMode = 'None'
                $graphics.PixelOffsetMode = 'Half'
                $graphics.FillPath($brush,$path)
                $graphics.FillRectangle($brush,$textLeft,$textTop,$textWidth,$stroke)
                $graphics.FillRectangle($brush,$secondLeft,$secondTop,$secondWidth,$stroke)
                # Average only the samples inside each output pixel; no blur or alpha sharpening.
                $antialiasedPixels = 0
                $minX = $minY = $size
                $maxX = $maxY = -1
                $mass = $momentX = $momentY = 0.0
                for ($y=0; $y -lt $size; $y++) {
                    for ($x=0; $x -lt $size; $x++) {
                        $coverage = 0
                        for ($dy=0; $dy -lt 8; $dy++) {
                            for ($dx=0; $dx -lt 8; $dx++) {
                                $coverage += $samples.GetPixel(($x*8+$dx),($y*8+$dy)).A
                            }
                        }
                        $alpha = [int][Math]::Round($coverage/64)
                        $bitmap.SetPixel($x,$y,[Drawing.Color]::FromArgb($alpha,$brush.Color))
                        if ($alpha -gt 0 -and $alpha -lt 255) { $antialiasedPixels++ }
                        if ($alpha -gt 0) {
                            $minX = [Math]::Min($minX,$x); $maxX = [Math]::Max($maxX,$x)
                            $minY = [Math]::Min($minY,$y); $maxY = [Math]::Max($maxY,$y)
                            $mass += $alpha
                            $momentX += ($x+0.5)*$alpha; $momentY += ($y+0.5)*$alpha
                        }
                    }
                }
                # Include the tail in the square bounds and keep the ink's center within 2% of the slot.
                if ($mass -eq 0 -or $maxX-$minX -ne $maxY-$minY -or
                    $minX -ne $size-1-$maxX -or $minY -ne $size-1-$maxY -or
                    [Math]::Abs($momentX/$mass-$size/2) -gt $size*0.02 -or
                    [Math]::Abs($momentY/$mass-$size/2) -gt $size*0.02) {
                    throw 'The complete bubble must remain square and visually centered.'
                }
                for ($x=0; $x -lt $textWidth; $x++) {
                    if ($bitmap.GetPixel(($textLeft+$x),$textTop).A -ne 255 -or
                        $bitmap.GetPixel(($textLeft+$x),($textTop-1)).A -ne 0 -or
                        $bitmap.GetPixel(($textLeft+$x),($textTop+$stroke)).A -ne 0 -or
                        ($x -lt $secondWidth -and $bitmap.GetPixel(($secondLeft+$x),$secondTop).A -ne 255)) {
                        throw 'Message strokes must have solid, pixel-aligned edges and a transparent gap.'
                    }
                }
                if ($antialiasedPixels -eq 0 -or $bitmap.GetPixel(0,0).A -ne 0) {
                    throw 'Curves must retain antialiasing and the background must stay transparent.'
                }
                $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
                if ($tone -eq 'black' -and $size -eq 64) {
                    $bitmap.Save((Join-Path $PSScriptRoot '../assets/tray-message.png'),[Drawing.Imaging.ImageFormat]::Png)
                }
                $images += ,$stream.ToArray()
            } finally {
                $stream.Dispose(); $graphics.Dispose(); $samples.Dispose(); $bitmap.Dispose(); $path.Dispose()
            }
        }
        $filename = if ($tone -eq 'black') { 'tray-message.ico' } else { 'tray-message.white.ico' }
        $destination = Join-Path $PSScriptRoot "../assets/$filename"
        $writer = [IO.BinaryWriter]::new([IO.File]::Create($destination))
        try {
            $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sizes.Count)
            $offset = 6+16*$sizes.Count
            for ($i=0; $i -lt $sizes.Count; $i++) {
                $writer.Write([byte]$sizes[$i]); $writer.Write([byte]$sizes[$i])
                $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]32)
                $writer.Write([uint32]$images[$i].Length); $writer.Write([uint32]$offset)
                $offset += $images[$i].Length
            }
            foreach ($image in $images) { $writer.Write([byte[]]$image) }
        } finally { $writer.Dispose() }
    } finally { $brush.Dispose() }
}

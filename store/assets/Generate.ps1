# Render the project mark into MSIX and Store listing PNGs using Windows WPF.
# Run from any directory with PowerShell 7 on Windows.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase

$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
[xml]$source = Get-Content -Raw (Join-Path $root 'assets/mark.svg')
$namespace = [System.Xml.XmlNamespaceManager]::new($source.NameTable)
$namespace.AddNamespace('svg', 'http://www.w3.org/2000/svg')
$paths = $source.SelectNodes('//svg:path', $namespace)
if ($paths.Count -eq 0) { throw 'The ClipSync mark has no paths.' }
$ink = [System.Windows.Media.BrushConverter]::new().ConvertFromString('#ff8036')
$backgroundBrush = [System.Windows.Media.BrushConverter]::new().ConvertFromString('#111113')

function Write-ClipSyncIcon([string]$Destination, [int]$Size, [bool]$Background) {
    $visual = [System.Windows.Media.DrawingVisual]::new()
    $drawing = $visual.RenderOpen()
    if ($Background) {
        $drawing.DrawRectangle($backgroundBrush, $null, [System.Windows.Rect]::new(0, 0, $Size, $Size))
    }
    # The mark has a 128-unit viewBox. Leave room around it for the Windows
    # tile and app-list surfaces. The SVG paths are parsed by WPF directly.
    $scale = $Size * 0.78 / 128
    $offset = $Size * 0.11
    $drawing.PushTransform([System.Windows.Media.TranslateTransform]::new($offset, $offset))
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new($scale, $scale))
    foreach ($path in $paths) {
        $geometry = [System.Windows.Media.Geometry]::Parse($path.GetAttribute('d'))
        $drawing.DrawGeometry($ink, $null, $geometry)
    }
    $drawing.Pop()
    $drawing.Pop()
    $drawing.Close()
    $bitmap = [System.Windows.Media.Imaging.RenderTargetBitmap]::new(
        $Size, $Size, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $encoder = [System.Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [System.IO.File]::Create($Destination)
    try { $encoder.Save($stream) } finally { $stream.Dispose() }
}

$listing = Join-Path $root 'store/listing/images'
[System.IO.Directory]::CreateDirectory($listing) | Out-Null
foreach ($icon in @(
    @{Name='StoreLogo.png'; Size=50},
    @{Name='Square44x44Logo.png'; Size=44},
    @{Name='Square150x150Logo.png'; Size=150}
)) {
    Write-ClipSyncIcon (Join-Path $PSScriptRoot $icon.Name) $icon.Size $false
    foreach ($scale in 125, 150, 200, 400) {
        $stem = [System.IO.Path]::GetFileNameWithoutExtension($icon.Name)
        $size = [int][Math]::Ceiling($icon.Size * $scale / 100)
        Write-ClipSyncIcon (Join-Path $PSScriptRoot "$stem.scale-$scale.png") $size $false
    }
}
foreach ($size in 16, 24, 32, 48, 256) {
    Write-ClipSyncIcon (Join-Path $PSScriptRoot "Square44x44Logo.targetsize-${size}_altform-unplated.png") $size $false
}
Write-ClipSyncIcon (Join-Path $listing 'app-tile-300.png') 300 $true

# Store 16:9 super hero art. This is original vector artwork, with the
# ClipSync mark and aligned playheads. No title or UI is included.
function Write-ClipSyncHero([string]$Destination) {
    $visual = [System.Windows.Media.DrawingVisual]::new()
    $drawing = $visual.RenderOpen()
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new(2, 2))
    function Convert-HeroBrush([string]$Hex) {
        return [System.Windows.Media.BrushConverter]::new().ConvertFromString($Hex)
    }
    function Draw-HeroPath([string]$Data, $Fill, $Stroke, [double]$Width) {
        $pen = $null
        if ($Stroke) {
            $pen = [System.Windows.Media.Pen]::new((Convert-HeroBrush $Stroke), $Width)
            $pen.StartLineCap = [System.Windows.Media.PenLineCap]::Round
            $pen.EndLineCap = [System.Windows.Media.PenLineCap]::Round
            $pen.LineJoin = [System.Windows.Media.PenLineJoin]::Round
        }
        $drawing.DrawGeometry($Fill, $pen, [System.Windows.Media.Geometry]::Parse($Data))
    }
    $back = [System.Windows.Media.LinearGradientBrush]::new(
        [System.Windows.Media.ColorConverter]::ConvertFromString('#161a22'),
        [System.Windows.Media.ColorConverter]::ConvertFromString('#2c1c15'),
        [System.Windows.Point]::new(0, 0), [System.Windows.Point]::new(1, 1))
    $drawing.DrawRectangle($back, $null, [System.Windows.Rect]::new(0, 0, 960, 540))
    $glow = [System.Windows.Media.RadialGradientBrush]::new()
    $glow.GradientStops.Add([System.Windows.Media.GradientStop]::new(
        [System.Windows.Media.ColorConverter]::ConvertFromString('#62502a16'), 0))
    $glow.GradientStops.Add([System.Windows.Media.GradientStop]::new(
        [System.Windows.Media.ColorConverter]::ConvertFromString('#00ff8036'), 1))
    $drawing.DrawEllipse($glow, $null, [System.Windows.Point]::new(527, 225), 465, 280)
    # Fine, low-contrast lines suggest time alignment.
    for ($x = 0; $x -lt 1000; $x += 32) {
        Draw-HeroPath "M$x 0 V540" $null '#18ffffff' 0.5
    }
    for ($y = 0; $y -lt 560; $y += 32) {
        Draw-HeroPath "M0 $y H960" $null '#14ffffff' 0.5
    }
    Draw-HeroPath 'M-60 440 C140 440 185 360 295 280 S530 85 750 90 S940 145 1030 90' $null '#40ff8036' 1.5
    Draw-HeroPath 'M-60 458 C140 458 185 378 295 298 S530 103 750 108 S940 163 1030 108' $null '#25ff8036' 1
    Draw-HeroPath 'M-60 476 C140 476 185 396 295 316 S530 121 750 126 S940 181 1030 126' $null '#18ff8036' 1
    # Three staggered, translucent play shapes share a single time marker.
    foreach ($layer in @(
        @{X=252; Y=126; Fill='#293b485a'; Edge='#586a788b'},
        @{X=334; Y=102; Fill='#363d3329'; Edge='#94775a44'},
        @{X=416; Y=78; Fill='#8c40291c'; Edge='#eaff8036'}
    )) {
        $drawing.PushTransform([System.Windows.Media.TranslateTransform]::new($layer.X, $layer.Y))
        Draw-HeroPath 'M0 26 Q0 0 24 12 L220 124 Q244 138 220 152 L24 264 Q0 278 0 251 Z' (Convert-HeroBrush $layer.Fill) $layer.Edge 1.5
        $drawing.Pop()
    }
    Draw-HeroPath 'M516 55 V382' $null '#80ff8036' 1.5
    Draw-HeroPath 'M507 56 L516 67 L525 56 Z' (Convert-HeroBrush '#ff8036') $null 0
    Draw-HeroPath 'M507 381 L516 370 L525 381 Z' (Convert-HeroBrush '#ff8036') $null 0
    # Render the same two paths used by the app icon.
    $drawing.PushTransform([System.Windows.Media.TranslateTransform]::new(420, 108))
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new(1.43, 1.43))
    foreach ($path in $paths) {
        Draw-HeroPath $path.GetAttribute('d') $ink $null 0
    }
    $drawing.Pop()
    $drawing.Pop()
    $drawing.Pop()
    $drawing.Close()
    $bitmap = [System.Windows.Media.Imaging.RenderTargetBitmap]::new(
        1920, 1080, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $encoder = [System.Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [System.IO.File]::Create($Destination)
    try { $encoder.Save($stream) } finally { $stream.Dispose() }
}
Write-ClipSyncHero (Join-Path $listing 'hero-1920x1080.png')

# Store portrait and square artwork may include the app name. Draw the
# bundled Geist Bold glyphs as vector outlines so the build does not depend
# on fonts installed on the developer's machine.
$displayFont = [System.Windows.Media.GlyphTypeface]::new(
    [uri]::new((Resolve-Path (Join-Path $root 'assets/fonts/Geist-Bold.ttf')).Path))

function Write-ClipSyncCover([string]$Destination, [int]$Width, [int]$Height) {
    $visual = [System.Windows.Media.DrawingVisual]::new()
    $drawing = $visual.RenderOpen()
    # Work in 720-wide portrait or 1080-wide square coordinates.
    $unitWidth = if ($Width -eq $Height) { 1080.0 } else { 720.0 }
    $unitHeight = $Height / ($Width / $unitWidth)
    $scale = $Width / $unitWidth
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new($scale, $scale))

    function Cover-Brush([string]$Hex) {
        return [System.Windows.Media.BrushConverter]::new().ConvertFromString($Hex)
    }
    function Cover-Color([string]$Hex) {
        return [System.Windows.Media.ColorConverter]::ConvertFromString($Hex)
    }
    function Cover-Path([string]$Data, $Fill, [string]$Stroke, [double]$Width) {
        $pen = $null
        if ($Stroke) {
            $pen = [System.Windows.Media.Pen]::new((Cover-Brush $Stroke), $Width)
            $pen.StartLineCap = [System.Windows.Media.PenLineCap]::Round
            $pen.EndLineCap = [System.Windows.Media.PenLineCap]::Round
            $pen.LineJoin = [System.Windows.Media.PenLineJoin]::Round
        }
        $drawing.DrawGeometry($Fill, $pen, [System.Windows.Media.Geometry]::Parse($Data))
    }

    $back = [System.Windows.Media.LinearGradientBrush]::new(
        (Cover-Color '#17191f'), (Cover-Color '#291c17'),
        [System.Windows.Point]::new(0, 0), [System.Windows.Point]::new(1, 1))
    $drawing.DrawRectangle($back, $null, [System.Windows.Rect]::new(0, 0, $unitWidth, $unitHeight))
    $glow = [System.Windows.Media.RadialGradientBrush]::new()
    $glow.GradientStops.Add([System.Windows.Media.GradientStop]::new((Cover-Color '#80452b19'), 0))
    $glow.GradientStops.Add([System.Windows.Media.GradientStop]::new((Cover-Color '#4033231b'), 0.48))
    $glow.GradientStops.Add([System.Windows.Media.GradientStop]::new((Cover-Color '#00291c17'), 1))
    $drawing.DrawEllipse($glow, $null, [System.Windows.Point]::new($unitWidth * 0.5, $unitHeight * 0.38),
        $unitWidth * 0.71, $unitHeight * 0.48)

    # Broad, quiet lines suggest the aligned replay tracks used in the
    # interface. The open lower area leaves room for Store overlays.
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new(($unitWidth / 720), ($unitHeight / 1080)))
    foreach ($line in @(
        'M-70 710 C120 710 163 579 305 477 S580 286 790 300',
        'M-70 734 C120 734 171 602 313 500 S588 309 790 323',
        'M-70 758 C120 758 179 625 321 523 S596 332 790 346'
    )) {
        Cover-Path $line $null '#38ff8036' 1.25
    }
    foreach ($line in @(
        'M-55 255 C110 255 200 195 296 124 S516 -28 780 18',
        'M-55 276 C110 276 200 216 296 145 S516 -7 780 39'
    )) {
        Cover-Path $line $null '#206c7788' 1
    }
    $drawing.Pop()

    $markSize = $unitWidth * $(if ($Width -eq $Height) { 0.43 } else { 0.48 })
    $markX = ($unitWidth - $markSize) / 2
    $markY = if ($Width -eq $Height) { $unitHeight * 0.09 } else { $unitHeight * 0.19 }
    $drawing.PushTransform([System.Windows.Media.TranslateTransform]::new($markX, $markY))
    $drawing.PushTransform([System.Windows.Media.ScaleTransform]::new(($markSize / 128), ($markSize / 128)))
    foreach ($path in $paths) {
        $drawing.DrawGeometry($ink, $null, [System.Windows.Media.Geometry]::Parse($path.GetAttribute('d')))
    }
    $drawing.Pop()
    $drawing.Pop()

    $title = 'ClipSync'
    $em = $unitWidth * 0.112
    $tracking = $em * -0.018
    $glyphs = foreach ($character in $title.ToCharArray()) {
        $glyph = [uint16]$displayFont.CharacterToGlyphMap[[int]$character]
        if (!$glyph) { throw "Missing glyph in the bundled font." }
        [pscustomobject]@{
            Index = $glyph
            Advance = $displayFont.AdvanceWidths[$glyph] * $em
        }
    }
    $titleWidth = ($glyphs | Measure-Object -Property Advance -Sum).Sum + ($glyphs.Count - 1) * $tracking
    $x = ($unitWidth - $titleWidth) / 2
    $baseline = $markY + $markSize + $em * 1.04
    $titleBrush = Cover-Brush '#f5f5f6'
    foreach ($glyph in $glyphs) {
        $drawing.PushTransform([System.Windows.Media.TranslateTransform]::new($x, $baseline))
        $drawing.DrawGeometry($titleBrush, $null, $displayFont.GetGlyphOutline($glyph.Index, $em, $em))
        $drawing.Pop()
        $x += $glyph.Advance + $tracking
    }
    $drawing.Pop()
    $drawing.Close()

    $bitmap = [System.Windows.Media.Imaging.RenderTargetBitmap]::new(
        $Width, $Height, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $encoder = [System.Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [System.IO.File]::Create($Destination)
    try { $encoder.Save($stream) } finally { $stream.Dispose() }
}

Write-ClipSyncCover (Join-Path $listing 'poster-1440x2160.png') 1440 2160
Write-ClipSyncCover (Join-Path $listing 'box-2160x2160.png') 2160 2160

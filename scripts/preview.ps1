# Export the native Rust renderer's samples, without capturing the desktop.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    cargo test --locked preview -- --ignored
    if ($LASTEXITCODE) { throw 'Preview rendering failed' }
    Add-Type -AssemblyName System.Drawing
    $null = New-Item -ItemType Directory -Force -Path 'docs\images'
    foreach ($name in 'preview', 'social-preview') {
        $bitmap = [Drawing.Bitmap]::FromFile("$PWD\target\$name.bmp")
        try {
            $bitmap.Save("$PWD\docs\images\$name.png", [Drawing.Imaging.ImageFormat]::Png)
        } finally { $bitmap.Dispose() }
    }
} finally { Pop-Location }

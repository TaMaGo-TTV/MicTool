# Baut MicTool-KI-1.zip, das Paket für die KI-Rauschunterdrückung. Nur nötig, wenn sich der Ordner ki ändert.
Push-Location "$PSScriptRoot\..\ki"
try {
    # Pfade dieses PCs (samt Benutzername) sollen nicht im Paket landen
    $flags = "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$PWD=MicTool-KI", '-Clink-arg=/PDBALTPATH:%_PDB%'
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release
    if ($LASTEXITCODE) { throw 'cargo build ist fehlgeschlagen' }
    $out = "$PWD\target\paket"
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item target\release\mictool_ki.dll "$out\MicTool-KI.dll" -Force
    Copy-Item LIZENZEN.txt "$out\LIZENZEN.txt" -Force
    $dll = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$out\MicTool-KI.dll"))
    if ($dll.Contains($env:USERPROFILE)) { throw 'Im Paket steht noch der Benutzerordner' }
    # Die Nummer ist die ABI aus ki\src\lib.rs
    Compress-Archive "$out\MicTool-KI.dll", "$out\LIZENZEN.txt" "$PWD\..\MicTool-KI-1.zip" -Force
    Get-Item "$out\MicTool-KI.dll", "$PWD\..\MicTool-KI-1.zip"
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}

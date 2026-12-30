# Baut target\installer\MicTool-Setup.exe. Braucht Rust und Inno Setup 6.
Push-Location "$PSScriptRoot\.."
try {
    # Pfade dieses PCs (samt Benutzername) sollen nicht im Programm landen
    $flags = "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$PWD=MicTool", '-Clink-arg=/PDBALTPATH:%_PDB%'
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release
    if ($LASTEXITCODE) { throw 'cargo build ist fehlgeschlagen' }
    $exe = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$PWD\target\release\mictool.exe"))
    if ($exe.Contains($env:USERPROFILE)) { throw 'Im Programm steht noch der Benutzerordner' }

    $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $iscc) { throw 'Inno Setup 6 fehlt: https://jrsoftware.org/isinfo.php' }
    # Der Virenscanner hält die frische Datei manchmal kurz fest, dann noch einmal
    foreach ($i in 1..6) {
        & $iscc /Qp installer\MicTool.iss
        if (-not $LASTEXITCODE) { break }
        Start-Sleep 2
    }
    if ($LASTEXITCODE) { throw 'Der Installer ließ sich nicht bauen' }
    Get-Item target\installer\MicTool-Setup.exe
} finally { Pop-Location }

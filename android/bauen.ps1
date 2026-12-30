# Baut android\MicTool.apk. Die fertige Datei liegt im Repo, damit MicTool sich auch ohne Android-Paket bauen lässt.
# Braucht JDK 21 und zwei Pakete von https://dl.google.com/android/repository/, entpackt nach bt und pf:
#   build-tools_r37_windows.zip und platform-36_r02.zip
# Der Signaturschlüssel gehört nicht ins Repo. Ohne ihn lassen sich spätere Fassungen nicht über die alte App installieren.
param(
    [string]$Paket = "$env:USERPROFILE\Android-Bau",
    [string]$Schluessel = "$env:LOCALAPPDATA\Programs\MicTool\.schluessel",
    [switch]$NeuerSchluessel
)
$ErrorActionPreference = 'Stop'
$hier = $PSScriptRoot
$bt = "$Paket\bt\android-37.0"
$jar = "$Paket\pf\android-36\android.jar"
$bau = Join-Path ([IO.Path]::GetTempPath()) ("mictool-apk-" + [guid]::NewGuid())
New-Item -ItemType Directory "$bau\klassen", "$bau\dex" | Out-Null

function Invoke-Schritt([string]$Name, [scriptblock]$Tun) {
    & $Tun
    if ($LASTEXITCODE -ne 0) { throw "$Name ist fehlgeschlagen" }
}

try {
    Invoke-Schritt 'Bilder' { & "$bt\aapt2.exe" compile --dir "$hier\res" -o "$bau\res.zip" }
    Invoke-Schritt 'Manifest' { & "$bt\aapt2.exe" link -I $jar --manifest "$hier\AndroidManifest.xml" --java "$bau\gen" -o "$bau\roh.apk" "$bau\res.zip" }
    $quellen = @(Get-ChildItem "$hier\src", "$bau\gen" -Recurse -Filter *.java | ForEach-Object FullName)
    Invoke-Schritt 'Java' { & javac -encoding UTF-8 --release 8 '-Xlint:all,-options,-serial' -cp $jar -d "$bau\klassen" $quellen }
    $klassen = @(Get-ChildItem "$bau\klassen" -Recurse -Filter *.class | ForEach-Object FullName)
    Invoke-Schritt 'Dex' { & java -cp "$bt\lib\d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib $jar --output "$bau\dex" $klassen }
    Push-Location "$bau\dex"
    try { Invoke-Schritt 'Packen' { & jar -uf "$bau\roh.apk" classes.dex } } finally { Pop-Location }
    Invoke-Schritt 'Ausrichten' { & "$bt\zipalign.exe" -f 4 "$bau\roh.apk" "$bau\gerade.apk" }

    if (-not (Test-Path "$Schluessel\mictool.p12")) {
        # Ein neuer Schlüssel heißt: alle müssen die App erst deinstallieren. Das darf nie aus Versehen passieren.
        if (-not $NeuerSchluessel) { throw "Der Signaturschlüssel fehlt in $Schluessel" }
        New-Item -ItemType Directory -Force $Schluessel | Out-Null
        $zufall = New-Object byte[] 24
        [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($zufall)
        [IO.File]::WriteAllText("$Schluessel\kennwort.txt", [BitConverter]::ToString($zufall).Replace('-', ''))
        Invoke-Schritt 'Schluessel' { & keytool -genkeypair -keystore "$Schluessel\mictool.p12" -storetype PKCS12 -storepass:file "$Schluessel\kennwort.txt" -alias mictool -keyalg RSA -keysize 3072 -validity 18250 -dname 'CN=MicTool' }
    }
    Invoke-Schritt 'Signieren' { & java -jar "$bt\lib\apksigner.jar" sign --ks "$Schluessel\mictool.p12" --ks-pass "file:$Schluessel\kennwort.txt" --v4-signing-enabled false --out "$bau\MicTool.apk" "$bau\gerade.apk" }
    Invoke-Schritt 'Signatur' { & java -jar "$bt\lib\apksigner.jar" verify --min-sdk-version 26 "$bau\MicTool.apk" }
    Copy-Item "$bau\MicTool.apk" "$hier\MicTool.apk" -Force
    '{0:N0} KB  {1}' -f ((Get-Item "$hier\MicTool.apk").Length / 1KB), "$hier\MicTool.apk"
} finally {
    Remove-Item -Recurse -Force $bau
}

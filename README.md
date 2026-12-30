# MicTool

Mikrofon-Werkzeug für Windows: jedes Mikro bekommt seine eigene Effektkette, dazu Auto-Einrichtung und Soundboard. Läuft im Infobereich, geschrieben in Rust, etwa 12 MB groß. Internet braucht es nur einmal für VB-CABLE.

## Herunterladen

**[MicTool-Setup.exe](../../releases/latest/download/MicTool-Setup.exe)** für Windows 10 und 11 (64 Bit). Adminrechte braucht der Installer nicht. Er ist nicht signiert, deshalb kann Windows SmartScreen beim ersten Start warnen: "Weitere Informationen", dann "Trotzdem ausführen".

## Einrichten

1. MicTool starten und bei "Es fehlt noch das virtuelle Mikrofon" auf **Einrichten** klicken. MicTool lädt [VB-CABLE](https://vb-audio.com/Cable/) (Donationware) vom Hersteller, prüft die Signatur und startet die Installation. Windows fragt nach Adminrechten und eventuell nach dem Treiber. Falls nötig, danach den PC neu starten.
2. Den Rest erledigt MicTool selbst:
   - Das virtuelle Mikrofon heißt **Mic-Tool** plus Name deines Mikros, zum Beispiel "Mic-Tool RØDE NT-USB Mini".
   - Das überzählige 16-Kanal-Gerät wird abgeschaltet. "Mic-Tool intern" bleibt als Wiedergabegerät übrig, darüber läuft der Ton.
   - Die Standard-Wiedergabe bleibt dein Kopfhörer, Standard-Mikrofon wird Mic-Tool.
3. In Discord dieses Mikrofon wählen und dort die Rauschunterdrückung ausschalten, sonst wird doppelt gefiltert.

Unter Einstellungen lässt sich das abschalten, dann stellt MicTool Namen, Geräte und Standard-Mikrofon wieder her. Die Deinstallation macht das von selbst, VB-CABLE bleibt dabei installiert.

Mehrere Mikros gleichzeitig landen gemischt im selben Kabel, es heißt dann nur "Mic-Tool". Wer sie getrennt braucht, installiert weitere Kabel von VB-Audio und wählt pro Mikro unter "Ausgang" ein eigenes Ziel.

## Auto-Einrichtung

Knopf oben beim Mikro. Sechs kurze Aufnahmen (Stille, Tippen, Mausklicks, Vorlesen, Flüstern, laut sprechen), zusammen rund 40 Sekunden. Wer nie flüstert, überspringt diesen Schritt, dann wird strenger gefiltert. Daraus entstehen Trittschall- und Brummfilter, Rauschunterdrückung, Gate, EQ, De-Esser, Kompressor und Limiter. MicTool schickt die Aufnahmen durch die fertige Kette, regelt nach und zeigt Vorher- und Nachher-Werte. Vergleichen, dann übernehmen oder verwerfen. Während der Aufnahmen hört dich niemand, gespeichert werden sie nicht.

## Klang

Neutral, Bass, Warm, Klar, V-Shape oder Radio: ein Klick über der Effektkette, im Schnellzugriff oder am Ende der Auto-Einrichtung. Die Profile ändern nur den Klang, die Sprache bleibt gleich laut. Stärke und Lautstärke lassen sich im Effekt "Klangprofil" regeln.

**Flüstern:** Der "Flüsterschutz" in der Rauschunterdrückung lässt anhaltendes leises Sprechen durch, kurze Geräusche wie Tippen nicht. Höher heißt empfindlicher, 0 schaltet ihn ab.

## Bedienung

- **Linksklick aufs Tray-Symbol:** Schnellzugriff (stumm, Effekte, Sounds). **Doppelklick:** großes Fenster. **Rechtsklick:** Menü.
- **Fenster schließen** beendet nur die Oberfläche. Audio und Tasten laufen weiter. Beenden geht über Tray-Menü oder Schnellzugriff.
- **Testaufnahme** (runder Knopf oben): kurz sprechen, dann läuft die Aufnahme in Schleife durch die Kette, während du an den Reglern drehst. Nur du hörst sie.
- **Presets** enthalten nur die Effektkette, nicht Tasten oder Ausgang.
- Effekte am Griff links ziehen, um die Reihenfolge zu ändern.
- Doppelklick auf einen Reglernamen stellt den Standardwert wieder her.

## Effekte

Rauschunterdrückung (RNNoise), Rausch-Gate mit Einmessen, Expander, Trittschallfilter, Brummfilter, 3-Band-EQ, parametrischer EQ mit Live-Spektrum, De-Esser, Kompressor, Upward Compressor, Auto-Pegel, Limiter, Klangprofil, Verstärkung, Sättigung, Polarität, VST-2.x-Plugins (64 Bit).

## Daten

Einstellungen liegen in `%APPDATA%\MicTool\config.json`. Für einen portablen Betrieb einen Ordner `mictool-daten` neben die EXE legen.

## Entwickeln

```powershell
cargo test
installer\bauen.ps1   # baut Programm und Installer, braucht Inno Setup 6
```

| Datei | Aufgabe |
|---|---|
| `model.rs` | Konfiguration, Parameter-Tabellen, Presets |
| `dsp.rs` | Effekte (48 kHz mono) |
| `setup.rs`, `setup_ui.rs` | Auto-Einrichtung: Auswertung und geführter Ablauf |
| `engine.rs` | WASAPI-Threads, Mischer, Driftausgleich |
| `cable.rs` | VB-CABLE installieren, benennen, zurücksetzen |
| `core.rs` | Kern-Thread, Speichern, Geräteerkennung |
| `vst.rs` | VST2-Host |
| `hotkeys.rs`, `tray.rs` | Globale Tasten, Infobereich |
| `ui.rs`, `widgets.rs` | Oberfläche (egui) |

`cargo run --release --example einrichten -- sprache.wav` prüft die Auto-Einrichtung ohne Mikro. `cargo run --example live` öffnet alle echten Mikros und zeigt Pegel, CPU und Aussetzer (vorher `MICTOOL_DIR` auf einen Testordner setzen). `tests/vst.rs` prüft mit `MICTOOL_TEST_VST` ein echtes Plugin.

## Herkunft und Lizenzen

- **Bibliotheken:** Liste und Lizenztexte stehen in `LIZENZEN-DRITTER.txt`.
- **Rauschunterdrückung:** [RNNoise](https://github.com/xiph/rnnoise) über `nnnoiseless` (BSD).
- **Zielklang der Auto-Einrichtung:** mittleres Sprachspektrum nach Byrne u. a., 1994.

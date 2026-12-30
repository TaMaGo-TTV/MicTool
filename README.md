# MicTool

Mikrofon-Werkzeug für Windows: jedes Mikro bekommt seine eigene Effektkette, dazu Auto-Einrichtung und Soundboard. Läuft im Infobereich, geschrieben in Rust, etwa 13 MB groß. Internet braucht es nur für VB-CABLE, Updates und das freiwillige KI-Paket.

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

Neutral, Bass, Warm, Klar, V-Shape, Radio, Podcast, Luftig oder Kräftig: ein Klick über der Effektkette, im Schnellzugriff oder am Ende der Auto-Einrichtung. Die Profile ändern nur den Klang, die Sprache bleibt gleich laut. Stärke und Lautstärke lassen sich im Effekt "Klangprofil" regeln.

**Flüstern:** Der "Flüsterschutz" in der Rauschunterdrückung lässt anhaltendes leises Sprechen durch, kurze Geräusche wie Tippen nicht. Höher heißt empfindlicher, 0 schaltet ihn ab.

**Tischstöße:** Der "Tischstoß-Filter" senkt die Tiefen nur in dem Moment ab, in dem jemand an den Tisch stößt oder ein P ploppt. Die Auto-Einrichtung baut ihn mit ein.

**Echo:** "Echo-Unterdrückung" rechnet heraus, was aus den Lautsprechern zurück ins Mikro kommt. Mit Kopfhörern überflüssig. Verzögerung 20 ms.

**KI-Rauschunterdrückung:** DeepFilterNet 3, gründlicher als RNNoise, dafür 40 ms Verzögerung. Das Paket ist größer als MicTool selbst und wird erst über den Knopf im Effekt geladen.

## Stumm-Anzeige

Zeigt über allen Fenstern, dass das Mikro stumm ist: als Schild, Symbol oder Leiste, auch mehrere zugleich. Jede Form ist einzeln schaltbar und hat eigene Größe und Lage. Sichtbar ist sie solange stumm, nur kurz beim Umschalten oder immer. Mit "Frei verschieben" lässt sie sich mit der Maus an jede Stelle ziehen, auch auf einen anderen Bildschirm. Wer stumm redet, wird in Orange gewarnt. An und aus geht auch per Taste oder im Menü des Infobereichs.

Klicks gehen hindurch, für Streams lässt sie sich verstecken. Im exklusiven Vollbild kann ein Spiel sie verdecken, im randlosen nicht.

## Profile je Programm

Unter Einstellungen einem Programm ein Klangprofil oder Preset zuordnen. Es gilt, solange das Programm läuft, danach kommt der normale Klang zurück. Laufen mehrere, zählt das oberste.

## Bedienung

- **Linksklick aufs Tray-Symbol:** Schnellzugriff (stumm, Effekte, Sounds). **Doppelklick:** großes Fenster. **Rechtsklick:** Menü.
- **Fenster schließen** beendet nur die Oberfläche. Audio und Tasten laufen weiter. Beenden geht über Tray-Menü oder Schnellzugriff.
- **Testaufnahme** (runder Knopf oben): kurz sprechen, dann läuft die Aufnahme in Schleife durch die Kette, während du an den Reglern drehst. Nur du hörst sie.
- **Presets** enthalten nur die Effektkette, nicht Tasten oder Ausgang.
- Effekte am Griff links ziehen, um die Reihenfolge zu ändern.
- Doppelklick auf einen Reglernamen stellt den Standardwert wieder her.

## Effekte

Rauschunterdrückung (RNNoise), KI-Rauschunterdrückung (DeepFilterNet 3), Echo-Unterdrückung, Tischstoß-Filter, Rausch-Gate mit Einmessen, Expander, Trittschallfilter, Brummfilter, 3-Band-EQ, 10-Band-EQ, parametrischer EQ mit Vorlagen und Live-Spektrum, dynamischer EQ, Klangwaage, De-Esser, Kompressor, Upward Compressor, Auto-Pegel, Limiter, Klangprofil, Verstärkung, Sättigung, Polarität, VST-2.x-Plugins (64 Bit).

## Daten

Einstellungen liegen in `%APPDATA%\MicTool\config.json`. Für einen portablen Betrieb einen Ordner `mictool-daten` neben die EXE legen.

**Sicherung:** Unter Einstellungen in eine Datei sichern und wieder laden, zum Beispiel auf einem neuen PC. Die Audiodateien des Soundboards sind nicht dabei.

## Updates

MicTool lädt neue Versionen im Hintergrund, prüft die Prüfsumme und spielt sie beim nächsten Start ein, nie mittendrin. Abschalten geht in den Einstellungen. Quelle sind die Veröffentlichungen in diesem Repo. Weil es privat ist, geht das nur auf PCs, auf denen das GitHub-Werkzeug [gh](https://cli.github.com) installiert und mit einem berechtigten Konto angemeldet ist (`gh auth login`). MicTool ruft nur `gh` auf und bekommt den Zugangsschlüssel nie zu sehen. Alle anderen bekommen `MicTool-Setup.exe` von Hand. Wird das Repo öffentlich, klappt es ohne Änderung bei allen.

**Neue Version veröffentlichen:** Veröffentlichung mit dem Tag `v1.2.3` anlegen und `MicTool-Setup.exe` anhängen. `MicTool-KI-1.zip` muss nur einmal in irgendeiner Veröffentlichung liegen.

## Entwickeln

```powershell
cargo test
installer\bauen.ps1      # baut Programm und Installer, braucht Inno Setup 6
installer\bauen-ki.ps1   # baut das KI-Paket, nur nach Änderungen im Ordner ki
```

| Datei | Aufgabe |
|---|---|
| `model.rs` | Konfiguration, Parameter-Tabellen, Presets |
| `dsp.rs` | Effekte (48 kHz mono) |
| `setup.rs`, `setup_ui.rs` | Auto-Einrichtung: Auswertung und geführter Ablauf |
| `engine.rs` | WASAPI-Threads, Mischer, Driftausgleich |
| `cable.rs` | VB-CABLE installieren, benennen, zurücksetzen |
| `core.rs` | Kern-Thread, Speichern, Geräteerkennung |
| `echo.rs`, `deep.rs`, `ki/` | Echo-Unterdrückung, Anbindung des KI-Pakets, das Paket selbst |
| `apps.rs`, `update.rs` | Laufende Programme erkennen, Updates und KI-Paket laden |
| `overlay.rs` | Stumm-Anzeige über allen Fenstern |
| `vst.rs` | VST2-Host |
| `hotkeys.rs`, `tray.rs` | Globale Tasten, Infobereich |
| `ui.rs`, `widgets.rs` | Oberfläche (egui) |

`cargo run --release --example einrichten -- sprache.wav` prüft die Auto-Einrichtung ohne Mikro. `cargo run --example live` öffnet alle echten Mikros und zeigt Pegel, CPU und Aussetzer (vorher `MICTOOL_DIR` auf einen Testordner setzen). `tests/vst.rs` prüft mit `MICTOOL_TEST_VST` ein echtes Plugin.

## Herkunft und Lizenzen

- **Bibliotheken:** Liste und Lizenztexte stehen in `LIZENZEN-DRITTER.txt`.
- **Rauschunterdrückung:** [RNNoise](https://github.com/xiph/rnnoise) über `nnnoiseless` (BSD).
- **KI-Rauschunterdrückung:** [DeepFilterNet 3](https://github.com/Rikorose/DeepFilterNet) über `deep-filter-rt` (MIT/Apache 2.0).
- **Echo-Unterdrückung:** AEC3 aus WebRTC über `sonora` (BSD).
- **Zielklang der Auto-Einrichtung:** mittleres Sprachspektrum nach Byrne u. a., 1994.

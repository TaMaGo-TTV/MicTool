# MicTool

Mikrofon-Werkzeug für Windows: jedes Mikro bekommt seine eigene Effektkette, dazu Auto-Einrichtung und Soundboard. Läuft im Infobereich, geschrieben in Rust, etwa 13 MB groß. Internet braucht es nur für VB-CABLE und Updates.

## Herunterladen

**[MicTool-Setup.exe](../../releases/latest/download/MicTool-Setup.exe)** für Windows 10 und 11 (64 Bit). Adminrechte braucht der Installer nicht. Er ist nicht signiert, deshalb kann Windows SmartScreen beim ersten Start warnen: "Weitere Informationen", dann "Trotzdem ausführen".

## Einrichten

1. MicTool starten und bei "Es fehlt noch das virtuelle Mikrofon" auf **Einrichten** klicken. MicTool lädt [VB-CABLE](https://vb-audio.com/Cable/) (Donationware) vom Hersteller, prüft die Signatur und startet die Installation. Windows fragt nach Adminrechten und eventuell nach dem Treiber. Falls nötig, danach den PC neu starten.
2. Den Rest erledigt MicTool selbst:
   - Das virtuelle Mikrofon heißt **Mic-Tool** plus Name deines Mikros, zum Beispiel "Mic-Tool RØDE NT-USB Mini".
   - Das überzählige 16-Kanal-Gerät wird abgeschaltet. "Mic-Tool intern" bleibt als Wiedergabegerät übrig, darüber läuft der Ton.
   - Die Standard-Wiedergabe bleibt dein Kopfhörer, Standard-Mikrofon wird Mic-Tool.
3. In Discord dieses Mikrofon wählen und dort die Rauschunterdrückung ausschalten, sonst wird doppelt gefiltert.

**Streamen in Discord:** Discord nimmt dabei den Ton aller Programme mit. MicTool nimmt seine Ausgaben davon aus, sonst hörten Zuschauer dich und deine Sounds doppelt. Das gilt, solange das virtuelle Mikrofon da ist.

Unter Einstellungen lässt sich das abschalten, dann stellt MicTool Namen, Geräte und Standard-Mikrofon wieder her. Die Deinstallation macht das von selbst, VB-CABLE bleibt dabei installiert.

Mehrere Mikros gleichzeitig landen gemischt im selben Kabel, es heißt dann nur "Mic-Tool". Wer sie getrennt braucht, installiert weitere Kabel von VB-Audio und wählt pro Mikro unter "Ausgang" ein eigenes Ziel.

## Auto-Einrichtung

Knopf oben beim Mikro. Sechs kurze Aufnahmen (Stille, Tippen, Mausklicks, Vorlesen, Flüstern, laut sprechen), zusammen rund 40 Sekunden. Wer nie flüstert, überspringt diesen Schritt, dann wird strenger gefiltert. Daraus entstehen Trittschall- und Brummfilter, Rauschunterdrückung, Gate, EQ, De-Esser, Kompressor und Limiter. MicTool schickt die Aufnahmen durch die fertige Kette, regelt nach und zeigt Vorher- und Nachher-Werte. Vergleichen, dann übernehmen oder verwerfen. Während der Aufnahmen hört dich niemand, gespeichert werden sie nicht.

## Klang

Neutral, Bass, Warm, Klar, V-Shape, Radio, Podcast, Luftig oder Kräftig: ein Klick im Überblick des Mikros, im Schnellzugriff oder am Ende der Auto-Einrichtung. Die Profile ändern nur den Klang, die Sprache bleibt gleich laut. Stärke und Lautstärke lassen sich im Effekt "Klangprofil" regeln.

**Flüstern:** Der "Flüsterschutz" in der Rauschunterdrückung lässt anhaltendes leises Sprechen durch, kurze Geräusche wie Tippen nicht. Höher heißt empfindlicher, 0 schaltet ihn ab.

**Tischstöße:** Der "Tischstoß-Filter" senkt die Tiefen nur in dem Moment ab, in dem jemand an den Tisch stößt oder ein P ploppt. Die Auto-Einrichtung baut ihn mit ein.

**Echo:** "Echo-Unterdrückung" rechnet heraus, was aus den Lautsprechern zurück ins Mikro kommt. Mit Kopfhörern überflüssig. Verzögerung 20 ms.

## Stumm-Anzeige

Zeigt über allen Fenstern, dass das Mikro stumm ist: als Schild, Symbol oder Leiste, auch mehrere zugleich. Jede Form ist einzeln schaltbar und hat eigene Größe und Lage. Sichtbar ist sie solange stumm, nur kurz beim Umschalten oder immer. Mit "Frei verschieben" lässt sie sich mit der Maus an jede Stelle ziehen, auch auf einen anderen Bildschirm. Wer stumm redet, wird in Orange gewarnt. An und aus geht auch per Taste oder im Menü des Infobereichs.

Klicks gehen hindurch, für Streams lässt sie sich verstecken. Im exklusiven Vollbild kann ein Spiel sie verdecken, im randlosen nicht.

## Soundboard

Dateien ins Fenster ziehen, Taste belegen, fertig. Über die drei Punkte einer Kachel lässt sich ein Sound zuschneiden sowie weich ein- und ausblenden. Die Datei selbst bleibt unverändert, und beim Anhören dort hörst nur du ihn.

## Mikro-Wächter

Meldet sich oben im Bild und mit einem Ton nur für dich, wenn ein laufendes Mikro die Verbindung verliert, 15 Sekunden lang überhaupt nichts mehr liefert oder dauernd übersteuert. Solange du in MicTool stumm bist, zählen Stille und Übersteuern nicht. Mikros, die in Sprechpausen von selbst ganz still werden, erkennt er und wartet dann drei Minuten. Jede Meldung ist einzeln abschaltbar.

## PC-Ton

"PC-Ton hinzufügen" unten in der Mikro-Liste schickt alles, was der PC abspielt, zusätzlich ins virtuelle Mikrofon: Musik, Spiele, Videos. Er steht dann wie ein Mikro in der Liste, mit eigener Lautstärke, Stummschaltung und Effekten, und ist mono. Discord oder TeamSpeak bleiben draußen, sonst hörten sich die Freunde selbst. Läuft beides, gilt das nur für Discord. Im Browser geöffnete Chats lassen sich nicht weglassen. Was MicTool selbst abspielt, ist nie dabei. Braucht Windows 11.

## Fernbedienung

Ab Werk aus. MicTool öffnet dafür einen kleinen Webserver auf Port 47370.

- **Handy:** Code scannen, dann lassen sich im Browser Mikros stummschalten und Sounds abspielen. Handy und PC müssen im selben Netz sein, beim ersten Mal fragt die Windows-Firewall.
- **Android-App:** Auf der Handy-Webseite "App nutzen" antippen, laden, installieren und "Mit der App verbinden" wählen. Die App kommt direkt vom PC (45 KB, ab Android 8). Sie hat zusätzlich eine Kachel für die Schnelleinstellungen und einen Stummknopf auf dem Sperrbildschirm.
- **Stream Deck:** Aktion "Website" mit einer der angezeigten Adressen, im Hintergrund aufgerufen. Alternativ die Aktion "Hotkey" mit einer in MicTool belegten Taste. Mit `/an` oder `/aus` hinter `stumm` und `mikro/<Nr>` wird fest geschaltet statt umgeschaltet.

Jede Adresse enthält einen zufälligen Schlüssel. Der des Stream Decks gilt nur auf diesem PC, der des Handys nur im Heimnetz und lässt sich jederzeit erneuern. Die Verbindung ist nicht verschlüsselt, also nichts für ein fremdes WLAN. In Sicherungen stehen die Schlüssel nicht.

## Profile je Programm

Unter Einstellungen einem Programm ein Klangprofil oder Preset zuordnen. Es gilt, solange das Programm läuft, danach kommt der normale Klang zurück. Laufen mehrere, zählt das oberste.

## Bedienung

- **Linksklick aufs Tray-Symbol:** Schnellzugriff (stumm, Effekte, Sounds). **Doppelklick:** großes Fenster. **Rechtsklick:** Menü.
- **Fenster schließen** beendet nur die Oberfläche. Audio und Tasten laufen weiter. Beenden geht über Tray-Menü oder Schnellzugriff.
- **Stummschalten:** auf "An" neben dem Mikro klicken oder unten rechts "Alle stummschalten". Solange dich niemand hört, ist das M oben links rot.
- **Überblick und Effekt:** Der Überblick zeigt Pegel, Klang und Equalizer. Ein Klick auf einen Effekt in der Liste öffnet seine Regler.
- **Testaufnahme** (runder Knopf unten): kurz sprechen, dann läuft die Aufnahme in Schleife durch die Kette, während du an den Reglern drehst. Nur du hörst sie.
- **Presets** enthalten nur die Effektkette, nicht Tasten oder Ausgang.
- Effekte am Griff rechts ziehen, um die Reihenfolge zu ändern.
- Doppelklick auf einen Reglernamen stellt den Standardwert wieder her.

## Effekte

Rauschunterdrückung (RNNoise), Echo-Unterdrückung, Tischstoß-Filter, Rausch-Gate mit Einmessen, Expander, Trittschallfilter, Brummfilter, 3-Band-EQ, 10-Band-EQ, parametrischer EQ mit Vorlagen und Live-Spektrum, dynamischer EQ, Klangwaage, De-Esser, Kompressor, Upward Compressor, Auto-Pegel, Limiter, Klangprofil, Verstärkung, Sättigung, Polarität, VST-2.x-Plugins (64 Bit).

## Daten

Einstellungen liegen in `%APPDATA%\MicTool\config.json`. Für einen portablen Betrieb einen Ordner `mictool-daten` neben die EXE legen.

**Sicherung:** Unter Einstellungen in eine Datei sichern und wieder laden, zum Beispiel auf einem neuen PC. Die Audiodateien des Soundboards sind nicht dabei.

## Updates

MicTool lädt neue Versionen im Hintergrund, prüft die Prüfsumme und spielt sie beim nächsten Start ein, nie mittendrin. Abschalten geht in den Einstellungen. Quelle sind die Veröffentlichungen in diesem Repo. Weil es privat ist, geht das nur auf PCs, auf denen das GitHub-Werkzeug [gh](https://cli.github.com) installiert und mit einem berechtigten Konto angemeldet ist (`gh auth login`). MicTool ruft nur `gh` auf und bekommt den Zugangsschlüssel nie zu sehen. Alle anderen bekommen `MicTool-Setup.exe` von Hand. Wird das Repo öffentlich, klappt es ohne Änderung bei allen.

**Neue Version veröffentlichen:** Veröffentlichung mit dem Tag `v1.2.3` anlegen und `MicTool-Setup.exe` anhängen.

## Entwickeln

```powershell
cargo test
installer\bauen.ps1      # baut Programm und Installer, braucht Inno Setup 6
android\bauen.ps1        # baut die Android-App neu, was sie braucht, steht oben in der Datei
```

| Datei | Aufgabe |
|---|---|
| `model.rs` | Konfiguration, Parameter-Tabellen, Presets |
| `dsp.rs` | Effekte (48 kHz mono) |
| `setup.rs`, `setup_ui.rs` | Auto-Einrichtung: Auswertung und geführter Ablauf |
| `engine.rs` | WASAPI-Threads, Mischer, Driftausgleich |
| `hidden.rs` | Ausgabe, die in Mitschnitten des PC-Tons fehlt |
| `cable.rs` | VB-CABLE installieren, benennen, zurücksetzen |
| `core.rs` | Kern-Thread, Speichern, Geräteerkennung |
| `echo.rs` | Echo-Unterdrückung |
| `apps.rs`, `update.rs` | Laufende Programme erkennen, Updates laden |
| `overlay.rs`, `guard.rs` | Anzeigen über allen Fenstern, Mikro-Wächter |
| `sound.rs` | Soundboard-Dateien laden und zuschneiden |
| `remote.rs`, `remote.html` | Fernbedienung für Handy und Stream Deck |
| `android/` | Android-App: Quellen, Bauskript und die fertige `MicTool.apk`, die im Programm steckt |
| `vst.rs` | VST2-Host |
| `hotkeys.rs`, `tray.rs` | Globale Tasten, Infobereich |
| `ui.rs`, `widgets.rs` | Oberfläche (egui) |

`cargo run --release --example einrichten -- sprache.wav` prüft die Auto-Einrichtung ohne Mikro. `cargo run --example live` öffnet alle echten Mikros und zeigt Pegel, CPU und Aussetzer (vorher `MICTOOL_DIR` auf einen Testordner setzen). `cargo run --release --example pcton` prüft den PC-Ton (Ablauf steht oben in der Datei). `cargo run --release --example stream` prüft, dass Mitschnitte MicTool nicht enthalten. `tests/vst.rs` prüft mit `MICTOOL_TEST_VST` ein echtes Plugin.

Die App ist auf 320 bis 800 dp Breite, 100 bis 200 % Schrift, quer und auf Falthandy geprüft. Nach Änderungen an `Main.java` wieder so prüfen. Neue Fassung der Android-App: `versionCode` im Manifest und `APP_VERSION` in `remote.rs` erhöhen, `android\bauen.ps1` laufen lassen und die APK mit einchecken. Der Signaturschlüssel liegt nur auf dem Bau-PC in `%LOCALAPPDATA%\Programs\MicTool\.schluessel` (versteckt).

## Herkunft und Lizenzen

- **Bibliotheken:** Liste und Lizenztexte stehen in `LIZENZEN-DRITTER.txt`.
- **Rauschunterdrückung:** [RNNoise](https://github.com/xiph/rnnoise) über `nnnoiseless` (BSD).
- **Echo-Unterdrückung:** AEC3 aus WebRTC über `sonora` (BSD).
- **Zielklang der Auto-Einrichtung:** mittleres Sprachspektrum nach Byrne u. a., 1994.

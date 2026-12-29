# 🎵 FunkyLights – Musikgesteuerte Lichtanlage in Rust

> **Lies diese Datei zu Beginn jedes neuen Chats in diesem Projekt.**
> Rolle von Claude: gemeinsam planen, danach programmiert Claude.

---

## Projektziel

Ein in **Rust** geschriebenes System, das auf einem **Raspberry Pi** läuft und:
- Musik über **Spotify Connect** oder **Bluetooth Audio** empfängt
- Den Audio-Stream **per FFT analysiert** (Frequenzkanäle, keine reine Beat-Detection)
- **PAR-Scheinwerfer** über einen **USB→DMX-Adapter** ansteuert
- Eine **responsive Web-App** als Steuerung für das Handy bereitstellt (auch mobil/Hotspot)
- Sowohl **vollautomatisch** auf Musik reagiert, als auch **manuelle Szenen/Overrides** erlaubt
- Szenen werden **persistent gespeichert** (SQLite, Musik-Looks in TOML)

---

## Hardware

| Komponente | Details |
|---|---|
| Computer | Raspberry Pi 3B/3B+ (evtl. später Pi 5) |
| DMX-Adapter | USB→DMX via FTDI (VID 0x0403, PID 0x6001) – **funktioniert bereits** |
| Fixtures | 4–6× PAR-Scheinwerfer, **8-Kanal-Modus** |
| Audio Output | Bluetooth-Box oder Aux |
| Audio Input (Analyse) | Interner Audio-Loopback vom Stream |
| Netzwerk | WLAN oder **Pi als Hotspot** (mobiler Betrieb) |

---

## Fixture-Profil (PAR, 8-Kanal)

| Kanal (Offset) | Funktion |
|---|---|
| 0 | Dimmer |
| 1 | Red |
| 2 | Green |
| 3 | Blue |
| 4 | White |
| 5 | Programme |
| 6 | Macro Mode |
| 7 | Strobe |

---

## DMX-Code (fl-dmx)

- Verwendet `libftdi1-sys` direkt (kein `serialport`)
- `DmxController`: verwaltet FTDI-Kontext, DMX-Universe `[u8; 513]`, eigener Sender-Thread mit Break/MAB-Timing
- Low-level API: `set_channel` / `set_channels` / `clear` – bewusst **kein** `DmxFixture`-Struct.
  Die Fixture→Kanal-Übersetzung liegt in `fl-engine::mapping` (siehe Architekturentscheidung), damit `fl-dmx` keine Abhängigkeit zu `fl-config` bekommt
- **Bug gefixt:** `set_channel` nutzt `universe[channel]` (1-basiert, universe[0] = Startcode)

---

## Nutzer & Kontext

- **Rust-Kenntnisse:** Mittelstufe (Grundlagen sitzen), Java-Background
- **Lernziel:** Rust wird in einem anderen Projekt vertieft, hier geht es ums Vorankommen
- **Rolle von Claude:** Planung gemeinsam, Umsetzung durch Claude
- **Zielgruppe:** Eigener Gebrauch (Partys, Events, Heimkino etc.)
- **Open Source:** Mögliche Option wenn Projekt gut wird – Best Practices von Anfang an

---

## Systemarchitektur

```
┌─────────────────────────────────────────────────────┐
│                  Raspberry Pi                       │
│                                                     │
│  ┌─────────────┐     ┌──────────────────────────┐  │
│  │   Audio     │     │     Rust Core Engine      │  │
│  │  (Spotify   │────▶│  ┌────────────────────┐  │  │
│  │  Connect /  │     │  │  FFT-Analyser      │  │  │
│  │  Bluetooth) │     │  │  (rustfft / cpal)  │  │  │
│  └─────────────┘     │  └────────┬───────────┘  │  │
│                       │           │               │  │
│  ┌─────────────┐     │  ┌────────▼───────────┐  │  │
│  │  Web-App    │     │  │  Light Engine      │  │  │
│  │  (axum /    │◀───▶│  │  Szenen, Cues,    │  │  │
│  │  WebSocket) │     │  │  Auto-Modus,       │  │  │
│  └─────────────┘     │  │  Persistenz        │  │  │
│        ▲              │  └────────┬───────────┘  │  │
│        │              │           │               │  │
│  📱 Handy             │  ┌────────▼───────────┐  │  │
│  (Hotspot /           │  │  DMX-Output        │  │  │
│   WLAN)               │  │  (fl-dmx)          │  │  │
│                       │  └────────────────────┘  │  │
│                       └──────────────────────────┘  │
└──────────────────────────────┬──────────────────────┘
                               │ USB
                        🔆 4–6× PAR-Scheinwerfer
```

---

## Workspace-Struktur (aktueller Stand)

```
funky_lights/
├── Cargo.toml              # Workspace-Root ([package] + [workspace])
├── src/
│   ├── main.rs             # Binary: verdrahtet AudioAnalyzer + Engine + DmxController
│   ├── manual.rs           # Manueller Modus zum Ausrichten (--manual)
│   └── portal.rs           # Verbindet Webportal und Engine, Port 8080
├── config/
│   ├── fixtures.toml       # Fixture-Profile + Instanzen (TOML)
│   ├── ambiences.toml      # Ambiente ohne Musik: Farben, Effekt und Tempo (TOML)
│   ├── looks.toml          # Musik-Looks: Farben und Bänder je Rolle (TOML)
│   └── audio.toml          # Audio-/FFT-/Kick-/Drop-Parameter (TOML)
├── fl-config/              # ✅ Fertig
│   └── src/
│       ├── lib.rs           # ChannelDef, FixtureProfile, Fixture, ConfigError
│       │                    # BandEnergies, BandConfig, AudioConfig
│       ├── raw.rs           # RawConfig, RawFixtureProfile, RawAudioConfig, ...
│       ├── convert.rs       # TryFrom Raw→Validated
│       ├── ambience.rs      # Ambience, Effect, load_ambiences()
│       ├── look.rs          # MusicLook, Role, load_music_looks()
│       └── loader.rs        # load_fixture_config(), load_audio_config()
├── fl-dmx/                 # ✅ Fertig
│   └── src/
│       └── lib.rs           # DmxController (FTDI), Universe [u8;513], Sender-Thread
├── fl-audio/               # ✅ Fertig
│   ├── src/
│   │   ├── lib.rs           # AudioAnalyzer, cpal-Stream, Arc<Mutex<BandEnergies>>
│   │   ├── pipeline.rs      # Pipeline + FrameOutput (offline-fähig, für Harness)
│   │   ├── debug_csv.rs     # Optionaler CSV-Mitschnitt der Pipeline-Stufen (Live-Audio)
│   │   ├── fft.rs           # SpectralAnalyzer: Hann, FFT, Flux, adaptiver Threshold, Gate
│   │   ├── drop.rs          # DropDetector: Kick + Bass kommen nach Breakdown zurück
│   │   └── norm.rs          # Normalizer: Envelope-Follower + adaptive Peak-Norm
│   ├── examples/
│   │   └── record_debug.rs  # Live-Mitschnitt ohne DMX-Adapter
│   └── tests/
│       └── harness.rs       # Offline-Test-Harness: synthetische Kicks + Metriken
├── fl-web/                 # Webportal (axum + WebSocket)
│   ├── src/
│   │   ├── lib.rs           # Server, hält alle offenen Seiten synchron
│   │   ├── lamp.rs          # Modus, Farbe, Helligkeit je Lampe
│   │   ├── scene.rs         # Inhalt einer gespeicherten Szene
│   │   ├── state.rs         # Gemeinsamer Zustand aller Seiten + ihre Anfragen
│   │   ├── store.rs         # SQLite: Szenen und letzter Zustand
│   │   └── index.html       # Die Seite, steckt per include_str! im Programm
│   └── tests/portal.rs      # Spricht mit dem Server wie die Seite
└── fl-engine/              # 🔄 fast fertig
    └── src/
        ├── lib.rs           # Engine-Render-Loop, Strobe-Handling
        ├── show.rs          # Aktueller Zustand + EngineHandle (Befehle zur Laufzeit)
        ├── ambience.rs      # Berechnet Farbverlauf und Flackern je Lampe
        ├── scene.rs         # Scene, FixtureAssignment, FrequencyResponse
        ├── mapping.rs       # apply_assignment: Bänder→DMX-Kanäle
        └── drop.rs          # DropStrobe: Blitze im Takt der Kicks nach einem Drop
```

---

## Geplante Crates / Bibliotheken

| Aufgabe | Crate |
|---|---|
| Audio-Capture (Loopback) | `cpal` |
| FFT-Analyse | `rustfft` |
| DMX über FTDI | `libftdi1-sys` – bestehender Code |
| Web-Server (REST + WS) | `axum` |
| Async Runtime | `tokio` |
| Serialisierung | `serde` / `serde_json` |
| Persistenz (Szenen) | `rusqlite` (SQLite wird mitkompiliert) |
| Bluetooth Audio (Pi-seitig) | System: `bluez` + `pipewire`/`pulseaudio` |
| Spotify Connect | System: `librespot` (eigenständiger Prozess) |
| Logging | `tracing` |
| Konfiguration | `toml` + `serde` |
| Pi als Hotspot | System: `hostapd` + `dnsmasq` |

---

## Meilensteine / Phasen

### ✅ Phase 0 – Vorbereitung (erledigt)
- [x] USB→DMX-Adapter ansprechbar
- [x] DMX-Frames senden funktioniert

### ✅ Phase 1 – Workspace & Fundament (erledigt)
- [x] Cargo Workspace aufsetzen
- [x] `fl-config`-Crate: Fixture-Typen, Raw-Typen, TryFrom, ConfigError, TOML-Loader
- [x] Flexibles Fixture-System (generische Kanäle per TOML, Arc<FixtureProfile>)
- [x] `fixtures.toml` angelegt und getestet
- [x] `fl-dmx`-Crate: bestehenden Code integriert, Bug gefixt, Fehlerbehandlung verbessert
- [x] Manuelle Test-Szene erfolgreich (fl-config + fl-dmx zusammen)

### ✅ Phase 2 – Audio-Analyse (erledigt)
- [x] `BandEnergies`, `BandConfig`, `AudioConfig` in `fl-config` (inkl. Getter, update())
- [x] `RawAudioConfig` + `load_audio_config()` Loader
- [x] `config/audio.toml` angelegt und getestet
- [x] `fl-audio` Crate angelegt (fft.rs, norm.rs, lib.rs)
- [x] Hann-Window + FFT mit `rustfft`
- [x] Frequenzband-Mapping (Sub-Bass / Bass / Mid / High)
- [x] Normalisierung (laufendes Maximum, Decay 0.999)
- [x] Smoothing (konfigurierbar via `audio.toml`)
- [x] Schreibt in `Arc<Mutex<BandEnergies>>` – getestet mit Mikrofon

### ✅ Phase 2b – Audio-Tuning für Kicks (erledigt)
Reine FFT-Amplitude reichte für knackige Kick-Reaktion nicht aus. Umbau der Sub-Bass-Verarbeitung:
- [x] **Spectral Flux** statt Amplitude für Sub-Bass (positive spektrale Differenz zum Vorframe) → misst Ereignisse (Kicks) statt Pegel. `SpectralAnalyzer`-Struct hält `previous_magnitudes` + wiederverwendeten FFT-Planner
- [x] **Rollendes FFT-Fenster** über mehrere Buffer (`fft_window_frames`, default 2 = 2048 Samples, 50 % Overlap) → schmalere Bins, trennt Kick (~50 Hz) sauberer von der Basslinie (~90 Hz+)
- [x] **Adaptiver Schwellwert**: **Median** der Flux-History × `flux_sensitivity` (Median statt Mittelwert, damit die Kicks ihn nicht selbst hochziehen) **plus** peak-relativer Boden (`flux_threshold_floor` × abklingendes Flux-Maximum) gegen Rausch-Flicker und Basslinien
- [x] **Gate + Refraktärzeit**: eine Schwellwert-Überschreitung öffnet das Gate für `KICK_OPEN_FRAMES`, damit Onset- und Sub-Phase eines Kicks zu **einem** Blitz verschmelzen; danach hält `kick_refractory_frames` das Gate zu, damit der Kick-Tail nicht nachtriggert
- [x] **Envelope Follower** (sofortiger Attack, konfigurierbarer Release `smoothing_sub_bass`) statt symmetrischem Smoothing → scharfer Blitz pro Kick, dazwischen dunkel
- [x] **Adaptive Peak-Normalisierung** für den Sub-Bass-Flux (abklingendes `flux_peak` mit `flux_peak_decay` + Stille-Boden `FLUX_PEAK_FLOOR`) → Kick-Helligkeit unabhängig von der Musiklautstärke. *(Hinweis: ersetzt die zwischenzeitlich verworfene „feste Divisor-Skalierung" – das adaptive Maximum-Tracking für Sub-Bass ist also wieder da, nur auf dem Flux statt der Amplitude)*
- [x] bass/mid/high bleiben bei Amplitude + Maximum-Tracking (Decay 0.995 / 0.997). Mid/High nutzen denselben Envelope Follower wie der Sub-Bass (Release `smoothing_mid` / `smoothing_high`), damit Claps und Hi-Hats sichtbar blitzen. Pegel unter der Stille-Schwelle (`*_SILENCE` in `norm.rs`) bleiben dunkel, damit Rauschen in Pausen nicht hochnormalisiert wird.
- [x] **Offline-Pipeline** (`pipeline.rs`, `FrameOutput` mit allen Zwischenstufen) + **Test-Harness** (`fl-audio/tests/harness.rs`): synthetische Kick-Szenarien mit Ground-Truth, CSV-Export nach `target/harness/*.csv`, Metriken (Erkennungsrate, False-Positives/min, Kontrast, Timing, Flash-Breite). Plot-Script `tools/plot_harness.py`
- [x] Finales Tuning autonom mit **Claude Fable 5** über die Harness-Metriken → deutlich besser als vorher
- [x] Alle Kick-Parameter liegen in `config/audio.toml` (`flux_sensitivity`, `flux_window_frames`, `flux_peak_decay`, `flux_threshold_floor`, `kick_refractory_frames`, `fft_window_frames`)
- Ergebnis: gut genug für echten Einsatz; "perfekt" ist bei Audio-Reaktion nicht das Ziel
- [x] **Live-Debug-CSV**: `--debug-csv [PFAD]` am Hauptprogramm oder `cargo run -p fl-audio --example record_debug` (ohne DMX-Adapter) schreibt pro Frame alle Pipeline-Stufen des Live-Audios nach `debug.csv`; `debug_plot.py` plottet sie. Datei-I/O läuft in eigenem Thread (`debug_csv.rs`), nicht im Audio-Callback
- TODO später: `//TODO: Write comments` in `fl-audio/src/lib.rs`

### 🔄 Phase 3 – Light Engine (fast fertig)
- [x] `fl-engine` Crate angelegt (scene.rs, drop.rs, mapping.rs, lib.rs)
- [x] Fixture-Assignment: feste Farbe + Frequenz-Response (gewichtete Summe)
- [x] Dimmer-Berechnung: `weighted_value()` auf `FrequencyResponse`
- [x] Drop-Detection (`fl-audio/src/drop.rs`): löst aus, wenn der Beat nach mindestens `drop_breakdown_secs` Breakdown in voller Stärke zurückkommt, nicht mehr beim Energie-Abfall. Bestätigt wird auf dem zweiten Kick, weil sich der erste nicht von einem Fill am Ende des Aufbaus unterscheiden lässt. Arbeitet pro Audio-Frame auf den rohen Pegeln und vergleicht nur Verhältnisse, ist also unabhängig von Lautstärke und Band-Normalisierung. Parameter `drop_*` in `config/audio.toml`, Regressionstests mit den Pegeln von Live-Aufnahmen (`fl-audio/tests/data/live_*.csv`)
- [x] Drop-Strobe: nach einem Drop blitzen die Lampen `strobe_duration_frames` lang bei jedem Kick weiß, dazwischen sind sie dunkel. Der eingebaute Strobe der Lampen (Kanal +7) bleibt aus, weil er dem Takt nicht folgen kann. Kommt etwa 1 s lang kein Kick, endet der Strobe vorzeitig. Das Szenen-Flag `drop_strobe` ist der Hauptschalter, das Flag der Zuweisung wählt die Lampe. Die Engine erkennt neue Drops am Zähler in `BandEnergies`
- [x] Engine-Loop: **15ms Takt** (~66 fps), `thread::spawn`
- [x] Szenen zur Laufzeit wechselbar (`EngineHandle::set_scene()`)
- [x] Default-Szene als Startzustand
- [x] Manueller Modus zum Ausrichten (`src/manual.rs`): `cargo run -- --manual` stellt die Lampen fest auf Weiß, Bedienung per Tastatur. Läuft ohne Audio und ohne Engine; statisches Licht im laufenden Betrieb stellt das Webportal
- [x] Grundfunktion getestet – Lampe reagiert auf Musik ✅
- [x] Profil-Rotation: Rollen (Farbe + Response) wandern per `rotation_period_secs` über die Fixtures. Offset-Index `(i + rotation_offset) % n`, Takt über `Instant`/`elapsed()` als Engine-State, Guard bei Periode ≤ 0. `apply_assignment` nimmt Fixture/Farbe/Response getrennt, damit Adresse (Slot `i`) und Rolle (Slot `i+offset`) gemischt werden können. Sanity-Check: `offset == 0` = identisches Verhalten wie ohne Rotation
- [x] Drop-Strobe nur bei passenden Liedern: Der Bass muss zwischen den Kicks weiterrollen (`drop_bass_fullness`, mittlerer / höchster Bass innerhalb eines Schlags). Gemessen an Live-Aufnahmen: Hip-Hop etwa 0,3, Eurodance 0,4, Tekk/Schranz/Trance 0,5 bis 0,75
- [ ] **TODO (du):** Drop-Erkennung mit Liedern gegenprüfen, die nicht zum Einstellen benutzt wurden (die sieben Aufnahmen bis 29.12. sind alle verbraucht): 2–3 harte Songs mit notierter Drop-Zeit und 2–3, bei denen kein Strobe kommen soll. Aufnehmen mit `cargo run -- --debug-csv name.csv`
- [x] Musik-Looks aus `config/looks.toml` statt fest in `main.rs`; Änderungen an der Datei gelten nach einem Neustart

### Phase 4 – Web-App & API
- [x] `axum`-Server, WebSocket für Live-Updates (`cargo run`, dann `http://<IP>:8080`, ohne Passwort)
- [x] Je Lampe Musik / Ambiente / Statisch / Aus, Farbe und Helligkeit. Die Rolle einer statischen Lampe fehlt der Musik, bis die Rotation sie weitergibt
- [x] Responsive Frontend
- [x] Szenen speichern, laden, umbenennen und löschen. Eine Szene enthält den Musik-Look und je Lampe Modus, Farbe und Helligkeit. Lampen und Looks werden über ihren Namen gefunden: Neue Lampen stehen in alten Szenen auf Musik, ein fehlender Look wird durch den ersten ersetzt
- [x] Nach einem Neustart gilt der letzte Zustand, auch ungespeichert. Er wird höchstens einmal pro Sekunde geschrieben
- [x] Modus „Ambiente“: ruhiges Licht ohne Musik (Kaminfeuer, Sonnenuntergang, Ozean, Regenbogen) aus `config/ambiences.toml`, Auswahl und Helligkeit im Portal, wird mit der Szene gespeichert. Kein Drop-Strobe auf diesen Lampen
- [x] Start ohne Audiogerät: Lampen auf „Musik“ bleiben dann dunkel, alles andere geht (nur `--debug-csv` braucht Audio)
- [ ] Eingebaute Presets der Lampen (Kanäle „Programme“ und „Macro Mode“) als weitere Auswahl (mögliche Erweiterung, braucht Modell oder Anleitung)
- [ ] Musik-Looks im Portal bearbeiten (mögliche Erweiterung)
- [ ] Live-FFT-Visualisierung (optional)
- [x] **Live-Szenenwechsel + Rotations-Reset**: `Engine::start()` liefert ein `EngineHandle`, dessen Befehle der Render-Loop über einen Channel abholt. Eine neue Szene startet die Rotation neu

### Phase 5 – Audio-Quellen
- [ ] `librespot` als Kindprozess (Spotify Connect)
- [ ] Bluetooth-Audio via `bluez` pairen & als Sink
- [ ] Beide Quellen auf Loopback routen

### Phase 6 – Netzwerk & Deployment
- [ ] Pi als WLAN-Hotspot (`hostapd` + `dnsmasq`)
- [ ] systemd-Service für automatischen Start
- [ ] Watchdog & Fehlerbehandlung
- [ ] Pi 5 Migration testen (optional)

---

## Architekturentscheidungen

| Entscheidung | Gewählt | Begründung |
|---|---|---|
| Portal-Protokoll | Nur WebSocket, kein REST | Seite schickt je Änderung eine Lampe, Server schickt immer den ganzen Zustand; dadurch bleiben mehrere Handys synchron |
| Speicherort der Szenen | `fl-web/src/store.rs`, Datei `funky_lights.db` neben `config/` | Eine Szene besteht aus den Einstellungen des Portals, die Engine kennt sie nicht. Inhalt als JSON, damit neue Felder kein Datenbank-Update brauchen |
| Effekte im Modus „Ambiente“ | In `fl-engine` berechnet, nicht die Presets der Lampen | Lampen laufen aufeinander abgestimmt, Farben und Tempo sind frei wählbar, keine Abhängigkeit vom Lampenmodell |
| Fixture→DMX Übersetzung | In `fl-engine`, nicht `fl-dmx` | `fl-dmx` bleibt low-level, keine Abhängigkeit zu `fl-config`, keine zirkulären Deps |

---

## Offene Entscheidungen

| Thema | Entscheidung | Status |
|---|---|---|
| Szenen-Persistenz | TOML für Musik-Looks + SQLite für User-Szenen | ✅ entschieden |
| Drop-Detection Parameter | Dauer des Breakdowns + wie viel stärker die Kicks zurückkommen – konfigurierbar in `audio.toml` | ✅ entschieden |

---

*Letzte Aktualisierung: 2026-12-29 (Modus „Ambiente“ ohne Musik)*

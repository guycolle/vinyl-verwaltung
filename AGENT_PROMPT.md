# AGENT_PROMPT: Vinyl-Verwaltung

## Ziel

Baue eine selbst gehostete Web-App zur Verwaltung einer Vinyl-Sammlung. Der Benutzer scannt einen Barcode oder fotografiert ein Albumcover, die App findet Interpret, Album und die exakte Pressung, zeigt Genre, Beschreibung und Titelliste und nimmt die Platte per Klick in die Bibliothek auf. Privates Projekt, mehrere Benutzer, Betrieb als ein Docker-Container auf Unraid hinter einem bestehenden Reverse Proxy (TLS endet dort).

Der Auftraggeber liest den Code nicht. Korrektheit muss deshalb durch Compiler, Tests und Lints abgesichert sein, nicht durch Review.

## Stack (verbindlich)

- Backend: Rust stable, Axum, SQLx mit SQLite (WAL-Modus, Migrationen via `sqlx migrate`), reqwest, tower-sessions (Session-Store in SQLite)
- Frontend: React, TypeScript, Vite, als PWA (Manifest, Service Worker nur für App-Shell), mobile-first
- Auslieferung: Frontend-Build wird ins Binary eingebettet (rust-embed). Ein Binary, ein Port.
- Docker: Multi-Stage-Build, schlankes Runtime-Image, Non-Root-User, Volume `/data` (Datenbank, Cover, Backups), `HEALTHCHECK` auf `/healthz`
- Zusätzlich: `docker-compose.yml` als Beispiel und ein Unraid-Template (XML) mit allen Variablen

Code, Kommentare, Commits und Branch-Namen auf Englisch. UI-Texte auf Deutsch in Schweizer Orthografie (ss statt ß, «Guillemets», 1'200).

## Authentifizierung: nur Microsoft Entra ID

- OpenID Connect, Authorization Code Flow mit PKCE, `state` und `nonce`. Verwende die Crate `openidconnect`, keine Eigenimplementation von Token-Validierung.
- Single-Tenant: Issuer und Tenant-ID strikt prüfen.
- Keine lokalen Passwörter, keine Registrierung.
- Zugriff nur für Benutzer auf einer Allowlist (`ALLOWED_USERS`, kommagetrennte E-Mail-Adressen oder Object-IDs). Benutzer werden beim ersten Login angelegt, Schlüssel ist die Entra Object-ID (`oid`), nicht die E-Mail.
- Session-Cookie: `Secure`, `HttpOnly`, `SameSite=Lax`, serverseitige Session, Ablauf nach 30 Tagen Inaktivität. Logout-Endpunkt.
- Alle Routen unter `/api` ausser Login-Callback und `/healthz` verlangen eine gültige Session. Jede Datenabfrage ist auf `user_id` der Session eingeschränkt. Schreibe dafür Tests, die Fremdzugriff (IDOR) explizit prüfen.
- CSRF-Schutz für schreibende Requests.

## Datenmodell

- `users`: id, entra_oid (unique), email, display_name, created_at
- `releases` (gemeinsamer Katalog): id, discogs_release_id, discogs_master_id, musicbrainz_release_id, artist, title, year, country, label, catalog_number, barcode, format, genres (JSON), styles (JSON), description, description_source, cover_path, raw_source (JSON), fetched_at
- `tracks`: id, release_id, position, title, duration
- `collection_items`: id, user_id, release_id, purchase_date, shop, price_cents, currency (Default CHF), media_condition, sleeve_condition, notes, created_at
- `wishlist_items`: id, user_id, release_id, notes, created_at
- `api_cache`: key, source, payload, expires_at
- `ai_usage`: id, user_id, model, created_at, prompt_tokens, completion_tokens

Zustand nach Goldmine-Skala (M, NM, VG+, VG, G+, G, F, P). Shops als Freitext mit Autovervollständigung aus den bisherigen Einträgen des Benutzers.

## Erkennungsablauf (deterministisch vor KI)

1. **Barcode**: Scan im Browser (native `BarcodeDetector`, mit Fallback-Bibliothek für iOS Safari). Suche in Discogs nach Barcode, bei null Treffern MusicBrainz. Kein KI-Aufruf.
2. **Coverfoto** (wenn kein Barcode): Client verkleinert das Bild auf max. 1'024 px Kantenlänge (JPEG). Backend sendet es an OpenRouter (Modell aus `OPENROUTER_MODEL`) und verlangt strukturiertes JSON: `artist`, `title`, `label`, `catalog_number`, `visible_text`, `confidence`. Antwort strikt validieren, bei ungültigem JSON einmal wiederholen, dann sauberer Fehler.
3. **Suche**: Discogs-Suche mit Interpret und Titel, Format Vinyl. Treffer nach Master gruppieren.
4. **Pressung wählen**: Liste der Pressungen mit Jahr, Land, Label, Katalognummer und Coverbild, filterbar. Falls das Modell eine Katalognummer gelesen hat, passende Pressungen zuoberst.
5. **Details laden**: Release-Details und Titelliste aus Discogs, Cover lokal unter `/data/covers` speichern.
6. **Beschreibung**: aus Last.fm (`album.getInfo`) oder Wikipedia. Nur wenn beide nichts liefern, erzeugt das LLM einen kurzen Text ausschliesslich aus den geladenen Fakten. `description_source` hält die Herkunft fest, KI-Texte werden in der UI als solche gekennzeichnet.
7. **Aufnehmen**: Dialog mit Kaufdatum (Default heute), optional Shop, Preis, Zustand Platte und Hülle, Notiz. Alternativ «Auf die Wunschliste».
8. **Manuelle Erfassung** als Ausweg für Platten, die keine Quelle kennt.

Das LLM liefert nie Titellisten, Genres oder Pressungsdaten. Diese kommen nur aus den Datenbanken.

## Externe APIs

- Discogs (Hauptquelle), MusicBrainz mit Cover Art Archive (Fallback), Last.fm oder Wikipedia (Beschreibung), OpenRouter (Vision).
- **Prüfe vor der Implementation die aktuelle Dokumentation jeder API** (Authentifizierung, Rate Limits, Pflicht-Header wie User-Agent, Nutzungsbedingungen zu Bildern und Caching). Verlasse dich nicht auf Trainingswissen.
- Ein Client-Modul pro API hinter einem Trait, damit Tests mit Fixtures laufen.
- Rate Limits clientseitig einhalten (Token Bucket), 429 mit Backoff behandeln.
- Antworten in `api_cache` ablegen (Suche 24 h, Release-Details 30 Tage).

## Schutz und Limiten

- KI-Aufrufe pro Benutzer und Tag begrenzen (`AI_DAILY_LIMIT`, Default 50), Zählung über `ai_usage`.
- Upload max. 10 MB, nur JPEG, PNG, WebP, HEIC. Bild serverseitig neu kodieren, EXIF entfernen.
- Rate Limiting auf allen schreibenden Endpunkten.
- Keine Secrets im Frontend, in Logs oder im Image. Security-Header setzen (CSP, HSTS, X-Content-Type-Options).

## UI

- **Bibliothek**: Raster mit Covern, Suche, Filter nach Genre, Sortierung nach Interpret, Kaufdatum, Jahr
- **Detail**: Cover, Pressungsdaten, Beschreibung, Titelliste, Kaufangaben (bearbeitbar), Löschen mit Bestätigung
- **Hinzufügen**: drei Einstiege (Barcode, Foto, Manuell), Kamera direkt per `capture`
- **Wunschliste**: Einträge mit «Gekauft» in die Sammlung übernehmen
- **Statistik** (klein): Anzahl Platten, Summe Kaufpreise, Verteilung nach Genre

## Konfiguration (Umgebungsvariablen)

`APP_URL`, `ENTRA_TENANT_ID`, `ENTRA_CLIENT_ID`, `ENTRA_CLIENT_SECRET`, `ALLOWED_USERS`, `SESSION_SECRET`, `OPENROUTER_API_KEY`, `OPENROUTER_MODEL`, `DISCOGS_TOKEN`, `LASTFM_API_KEY`, `AI_DAILY_LIMIT`, `DATA_DIR` (Default `/data`), `TZ` (Default `Europe/Zurich`)

Fehlende Pflichtvariablen führen beim Start zu einer klaren Fehlermeldung.

## Betrieb

- Tägliches Backup per `VACUUM INTO` nach `/data/backups`, die letzten 14 behalten
- Strukturierte Logs auf stdout
- `README.md` mit: Entra App-Registrierung Schritt für Schritt (Redirect-URI `APP_URL/auth/callback`), Unraid-Installation, Reverse-Proxy-Hinweise, Restore eines Backups

## Qualität

- `cargo clippy -- -D warnings` und `cargo fmt --check` müssen sauber sein, kein `unwrap()` ausserhalb von Tests
- Unit-Tests für jeden API-Client mit aufgezeichneten Fixtures
- Integrationstests für die Kernabläufe: Barcode-Suche, Foto-Erkennung (OpenRouter gemockt), Aufnahme in die Sammlung, Wunschliste, Zugriffsschutz zwischen Benutzern, KI-Tageslimit
- Frontend: TypeScript strict, ESLint, Tests für den Hinzufügen-Ablauf

## Vorgehen

Arbeite in Phasen und halte nach jeder Phase mit einer kurzen Zusammenfassung an:

1. Projektgerüst, Docker-Build, Healthcheck, Migrationen
2. Entra-Login, Sessions, Allowlist, Zugriffsschutz mit Tests
3. API-Clients (Discogs, MusicBrainz, Last.fm/Wikipedia) mit Cache und Fixtures
4. Barcode-Ablauf Ende zu Ende inklusive UI
5. Foto-Ablauf mit OpenRouter, Tageslimit
6. Bibliothek, Detail, Wunschliste, Statistik
7. Backup, Unraid-Template, README

Frage nach, bevor du vom Stack oder vom Datenmodell abweichst.

## Nicht im Umfang

Import/Export, Abgleich mit einer Discogs-Sammlung, offene Registrierung, native Apps, Wertermittlung über Marktpreise.

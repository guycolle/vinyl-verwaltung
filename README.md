# Vinyl-Verwaltung

Selbst gehostete Web-App für eine Plattensammlung. Barcode scannen oder Cover fotografieren, Pressung wählen, aufnehmen. Mehrere Benutzer, jeder mit eigener Bibliothek und Wunschliste. Anmeldung mit Microsoft Entra ID.

Die Anforderungen stehen in [AGENT_PROMPT.md](AGENT_PROMPT.md), die Abweichungen davon [am Ende](#abweichungen-von-den-anforderungen).

**Inhalt:** [Voraussetzungen](#voraussetzungen) · [Entra](#1-app-in-entra-registrieren) · [Zugänge](#2-zugänge-für-die-datenquellen) · [Unraid](#3-installation-auf-unraid) · [Reverse Proxy](#4-reverse-proxy) · [Prüfen](#5-prüfen) · [Konfiguration](#konfiguration) · [Backup und Restore](#backup-und-restore) · [Fehlersuche](#fehlersuche) · [Datenquellen](#datenquellen-und-ihre-bedingungen) · [Entwicklung](#entwicklung)

## Voraussetzungen

- Unraid oder ein anderer Docker-Host mit x86-64
- Reverse Proxy mit TLS-Zertifikat. Ohne HTTPS gibt der Browser die Kamera nicht frei, und die Anmeldung funktioniert nicht.
- Ein Microsoft-Entra-Mandant, in dem du Apps registrieren darfst

In dieser Anleitung heisst die Adresse der App `https://vinyl.example.com`.

## 1. App in Entra registrieren

1. Im [Microsoft Entra Admin Center](https://entra.microsoft.com) anmelden. Die Rolle «Anwendungsentwickler» genügt.
2. **Entra ID** → **App-Registrierungen** → **Neue Registrierung** (App registrations → New registration).
3. Name: `Vinyl-Verwaltung`.
4. Unterstützte Kontotypen: nur Konten in diesem Verzeichnis (Single tenant). Gäste des Verzeichnisses gehören dazu.
5. Umleitungs-URI: Plattform **Web**, Adresse `https://vinyl.example.com/auth/callback`. Sie muss genau `APP_URL` plus `/auth/callback` entsprechen.
6. **Registrieren**. Auf der Übersicht stehen zwei Werte:
   - Anwendungs-ID (Client) → `ENTRA_CLIENT_ID`
   - Verzeichnis-ID (Mandant) → `ENTRA_TENANT_ID`
7. **Zertifikate & Geheimnisse** → **Neuer geheimer Clientschlüssel**. Die Spalte **Wert** sofort kopieren → `ENTRA_CLIENT_SECRET`. Später zeigt Entra den Wert nicht mehr. Die Spalte «Geheime ID» ist der falsche Wert.
8. Das Ablaufdatum in den Kalender eintragen. Nach höchstens 24 Monaten läuft der Schlüssel ab, und niemand kann sich mehr anmelden, bis ein neuer eingetragen ist.

API-Berechtigungen und Einstellungen für implizite Tokens sind nicht nötig.

**Wer darf hinein?** `ALLOWED_USERS` enthält Objekt-IDs oder E-Mail-Adressen, getrennt mit Komma. Die Objekt-ID steht unter **Entra ID** → **Benutzer** → Benutzer wählen → **Objekt-ID**. Sie ist die bessere Wahl, weil sie sich nie ändert und nicht an eine andere Person übergehen kann. Wer nicht auf der Liste steht, wird nach der Anmeldung abgewiesen. Wer von der Liste gestrichen wird, verliert den Zugriff nach dem Neustart des Containers sofort, auch mit offener Sitzung.

## 2. Zugänge für die Datenquellen

| Dienst | Wo | Variable |
| --- | --- | --- |
| Discogs | [Einstellungen → Entwickler](https://www.discogs.com/settings/developers) → «Generate new token» | `DISCOGS_TOKEN` |
| OpenRouter | [Keys](https://openrouter.ai/settings/keys), am besten mit einem Kreditlimit | `OPENROUTER_API_KEY` |
| Last.fm (freiwillig) | [API-Konto](https://www.last.fm/api/account/create) | `LASTFM_API_KEY` |

MusicBrainz, Cover Art Archive und Wikipedia brauchen keinen Schlüssel.

**Modell wählen:** `OPENROUTER_MODEL` ist die Kennung aus der [Modellliste](https://openrouter.ai/models?input_modalities=image&supported_parameters=structured_outputs) in der Form `anbieter/modell`. Das Modell muss Bilder lesen und «structured outputs» beherrschen. Die App schliesst Anbieter aus, die Anfragen dauerhaft speichern oder damit trainieren (`data_collection: deny`). Ein Modell, das nur bei solchen Anbietern läuft, meldet deshalb einen Fehler. Wer auch eine kurze Speicherung ausschliessen will, aktiviert in den Einstellungen von OpenRouter «Zero Data Retention». `check-sources` zeigt das ([Prüfen](#5-prüfen)).

## 3. Installation auf Unraid

### Image bereitstellen

Der Workflow [ci.yml](.github/workflows/ci.yml) baut das Image nach jedem Push auf `main` und legt es unter `ghcr.io/guycolle/vinyl-verwaltung` ab. Weil das Repository privat ist, ist auch das Image privat. Zwei Wege:

- **Image öffentlich stellen:** auf GitHub unter Packages → vinyl-verwaltung → Package settings → Change visibility. Es enthält keine Zugangsdaten und keine Daten.
- **Auf Unraid anmelden:** ein Token (classic) mit dem Recht `read:packages` erstellen, dann im Terminal `docker login ghcr.io`. Unraid lädt sein System beim Start in den Arbeitsspeicher, die Anmeldung kann deshalb nach einem Neustart fehlen.

Ohne GitHub geht es auch: `docker build -t vinyl-verwaltung .` im Projektordner, danach im Template als Repository `vinyl-verwaltung` eintragen.

### Container anlegen

1. [unraid/vinyl-verwaltung.xml](unraid/vinyl-verwaltung.xml) als `/boot/config/plugins/dockerMan/templates-user/my-vinyl-verwaltung.xml` auf den USB-Stick von Unraid kopieren.
2. **Docker** → **Add Container** → bei **Template** `vinyl-verwaltung` wählen.
3. Alle Felder ausfüllen. In der erweiterten Ansicht bei «WebUI» und «Icon URL» `vinyl.example.com` durch die eigene Adresse ersetzen.
4. Session Secret erzeugen, zum Beispiel im Terminal von Unraid mit `openssl rand -base64 48`.
5. **Apply**.

Fehlt eine Angabe, beendet sich der Container. Das Log nennt dann alle fehlenden oder ungültigen Variablen auf einmal.

### Speicherort der Daten

SQLite braucht einen lokalen Datenträger. Der Ordner `appdata` gehört auf einen Pool (Cache), nicht auf das Array und nicht auf eine Netzwerkfreigabe. Empfohlen ist, für die Freigabe `appdata` den exklusiven Zugriff zu nutzen (Settings → Global Share Settings → Permit exclusive shares). Dann umgeht `/mnt/user/appdata` die FUSE-Schicht, über die es bei SQLite Berichte von beschädigten Datenbanken gibt. Alternativ den Pfad direkt auf den Pool legen, zum Beispiel `/mnt/cache/appdata/vinyl-verwaltung`. Den Pfad nach der Installation nicht mehr wechseln, ohne die Daten mitzunehmen.

Der Container läuft als Benutzer 99:100 (nobody:users), wie auf Unraid üblich. Meldet das Log, dass das Datenverzeichnis nicht beschreibbar ist:

```sh
chown -R 99:100 /mnt/user/appdata/vinyl-verwaltung
```

### Andere Docker-Hosts

```sh
cp .env.example .env         # ausfüllen
mkdir -p data && sudo chown 99:100 data
docker compose up -d
```

## 4. Reverse Proxy

Der Proxy beendet TLS und leitet an Port 8080 des Containers weiter. Wichtig:

- `Host` muss die öffentliche Adresse bleiben.
- `X-Forwarded-For` muss die Adresse des Besuchers enthalten. Caddy, SWAG und Nginx Proxy Manager setzen sie von sich aus. Die App begrenzt damit die Anmeldeversuche pro Adresse. Fehlt die Angabe, teilen sich alle ein Limit, und eine fremde Person kann die Anmeldung für alle blockieren.
- Uploads bis 11 MB erlauben. Bei nginx ist die Vorgabe 1 MB, damit scheitern Fotos.
- Antworten dürfen bis zu 120 Sekunden dauern. Die Erkennung eines Fotos braucht je nach Modell Zeit.
- Keinen zusätzlichen Zugriffsschutz (Basic Auth, Authelia) davorschalten, ohne `/auth/callback` und die PWA zu testen.
- Den Port 8080 nicht direkt ins Internet öffnen.

nginx, SWAG oder Nginx Proxy Manager (dort unter «Advanced»):

```nginx
location / {
    proxy_pass http://192.168.1.10:8080;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto https;
    client_max_body_size 11m;
    proxy_read_timeout 130s;
}
```

Caddy:

```caddy
vinyl.example.com {
    reverse_proxy 192.168.1.10:8080
}
```

## 5. Prüfen

Diesen Schritt nicht auslassen. Bei der Entwicklung waren die Dienste nicht erreichbar, ein Teil der Testdaten ist deshalb nach der Dokumentation geschrieben und nicht aufgezeichnet ([Details](backend/tests/fixtures/README.md)). Erst dieser Befehl zeigt, ob die App die echten Antworten versteht:

```sh
docker exec vinyl-verwaltung vinyl-verwaltung check-sources
```

Er fragt jeden Dienst mit den eingetragenen Zugangsdaten nach einem bekannten Album, inklusive zweier bezahlter Aufrufe des KI-Modells, einer davon mit Websuche (zusammen wenige Rappen), und verändert keine Daten. Meldet er «ohne Treffer für ein bekanntes Album», passt die App nicht zum Format des Diensts. Danach die App im Browser öffnen und anmelden. Erst dabei zeigt sich, ob der Clientschlüssel von Entra stimmt.

Auf dem Telefon lässt sich die App installieren: iPhone in Safari über «Teilen» → «Zum Home-Bildschirm», Android in Chrome über das Menü → «App installieren».

## Konfiguration

| Variable | Pflicht | Bedeutung |
| --- | --- | --- |
| `APP_URL` | ja | Öffentliche Adresse mit `https://`, ohne Pfad |
| `ENTRA_TENANT_ID` | ja | Verzeichnis-ID |
| `ENTRA_CLIENT_ID` | ja | Anwendungs-ID |
| `ENTRA_CLIENT_SECRET` | ja | Wert des Clientschlüssels |
| `ALLOWED_USERS` | ja | Objekt-IDs oder E-Mail-Adressen, mit Komma getrennt |
| `SESSION_SECRET` | ja | Mindestens 32 Zeichen. Eine Änderung meldet alle ab |
| `OPENROUTER_API_KEY` | ja | |
| `OPENROUTER_MODEL` | ja | `anbieter/modell` |
| `DISCOGS_TOKEN` | ja | |
| `LASTFM_API_KEY` | nein | Zusätzliche Quelle für Beschreibungen |
| `API_CONTACT` | nein | E-Mail-Adresse oder Website, unter der MusicBrainz, Wikipedia und Discogs dich erreichen. MusicBrainz und Wikimedia bitten darum. Die Angabe geht mit jeder Anfrage an diese drei Dienste, an keine anderen |
| `AI_DAILY_LIMIT` | nein | KI-Aufrufe pro Benutzer und Tag, Vorgabe 50. Mit 0 ist die KI aus |
| `TZ` | nein | Zeitzone für Tageslimit und Backup, Vorgabe `Europe/Zurich` |
| `DATA_DIR` | nein | Vorgabe `/data`, im Container nicht ändern |
| `RUST_LOG` | nein | Umfang der Logs, Vorgabe `info` |

Die KI kommt an drei Stellen zum Einsatz: beim Erkennen eines Fotos, für eine Beschreibung, wenn weder Wikipedia noch Last.fm eine hat, und bei «Jetzt kaufen» auf der Wunschliste. Alle drei zählen zum Tageslimit.

«Jetzt kaufen» sucht über OpenRouter im Web nach Shops, die in die Schweiz liefern. Die Suche startet erst beim Klick, macht höchstens zwei Suchanfragen und kostet je nach Modell einige Rappen. Das Modell muss dafür «tools» beherrschen. Die App zeigt nur Seiten, die in den Treffern der Suchmaschine vorkommen. Liefert OpenRouter die Treffer nicht mit, erscheinen die Links mit dem Hinweis, dass sie nicht geprüft sind. Anzahl und tiefster Preis der Angebote auf Discogs kommen von der Schnittstelle von Discogs, ohne KI.

Titellisten, Genres und Pressungsdaten stammen nie von der KI.

## Backup und Restore

Die App sichert die Datenbank einmal pro Tag nach `/data/backups/vinyl-JJJJ-MM-TT.db`, prüft die Kopie und behält die letzten 14. Verpasste Backups holt sie nach dem Start nach.

Zwei Dinge deckt das nicht ab:

- **Cover** liegen als Dateien in `/data/covers` und sind nicht in der Datenbank. Die App löscht ein Cover erst, wenn es 30 Tage alt ist und weder die Datenbank noch eines der 14 Backups es kennt. Ein Restore findet die Bilder deshalb wieder.
- Die Backups liegen auf demselben Datenträger wie die Datenbank.

Sichere deshalb den ganzen Ordner `appdata/vinyl-verwaltung` zusätzlich an einen anderen Ort, zum Beispiel mit dem Plugin «Appdata Backup».

### Restore

Beispiel für das Backup vom 24. Dezember 2026, im Terminal von Unraid:

```sh
cd /mnt/user/appdata/vinyl-verwaltung
ls backups                                      # welche Backups gibt es?
BACKUP=backups/vinyl-2026-12-24.db

test -f "$BACKUP" && mkdir vorher && docker stop vinyl-verwaltung &&
  mv vinyl.db* vorher/ &&                       # den jetzigen Stand aufheben
  cp "$BACKUP" vinyl.db && chown 99:100 vinyl.db &&
  docker start vinyl-verwaltung
```

Die Befehle hängen mit `&&` zusammen: Schlägt einer fehl, laufen die folgenden nicht. Gibt es den Ordner `vorher` schon, zuerst umbenennen.

`vinyl.db*` umfasst auch `vinyl.db-wal` und `vinyl.db-shm`. Wichtig ist, dass keine alte `vinyl.db-wal` neben der neuen `vinyl.db` liegt. Sonst kann SQLite beide vermischen. Wenn alles stimmt, den Ordner `vorher` löschen.

Eine neuere Version der App kann ein älteres Backup lesen und passt es beim Start an. Umgekehrt geht es nicht.

## Fehlersuche

Die Logs sind JSON-Zeilen auf stdout: `docker logs vinyl-verwaltung`.

| Problem | Ursache |
| --- | --- |
| Container startet nicht | `docker logs` nennt die Variablen, die fehlen oder ungültig sind |
| `AADSTS50011` bei der Anmeldung | Die Umleitungs-URI in Entra entspricht nicht `APP_URL` plus `/auth/callback` |
| Anmeldung endet mit einem Fehler, Log nennt `code exchange failed` | Clientschlüssel falsch oder abgelaufen, oder die ID statt des Werts eingetragen |
| «Dieses Konto hat keinen Zugriff» nach der Anmeldung | Das Konto fehlt in `ALLOWED_USERS`. Das Log nennt die Objekt-ID |
| Anmeldung beginnt immer wieder von vorne | Aufruf ohne HTTPS oder unter einer anderen Adresse als `APP_URL` |
| Kamera bleibt schwarz oder fehlt | Kein HTTPS, oder die Berechtigung im Browser ist abgelehnt |
| Fotos scheitern sofort | Upload-Limit des Reverse Proxy, siehe [oben](#4-reverse-proxy) |
| Foto-Erkennung meldet, dass die KI nicht verfügbar ist | Modell prüfen mit `check-sources` |

Das Image enthält keine Shell. «Console» in Unraid funktioniert deshalb nicht, `docker exec` mit `vinyl-verwaltung check-sources` schon.

## Datenquellen und ihre Bedingungen

- **Discogs:** Diese App verwendet die Schnittstelle von Discogs, gehört aber nicht zu Discogs und wird von Discogs weder unterstützt noch empfohlen. «Discogs» ist eine Marke der Zink Media, LLC. Die App zeigt diesen Hinweis auf der Kontoseite, mit dem englischen Originaltext zum Aufklappen, und verlinkt bei jeder Platte die Quelle. Die Anforderungen verlangen einen Cache von 30 Tagen und lokale Cover. Die [Nutzungsbedingungen](https://support.discogs.com/hc/en-us/articles/360009334593-API-Terms-of-Use) verlangen für einen Teil der Daten kürzere Fristen und schränken die Nutzung von Bildern ein. Lies sie, bevor du die App über den privaten Rahmen hinaus betreibst. Die Fristen stehen im Modul `lifetime` in `backend/src/sources/upstream.rs`. Platten in einer Sammlung bleiben unabhängig davon gespeichert.
- **MusicBrainz:** höchstens eine Anfrage pro Sekunde, das hält die App ein. Kontaktangabe über `API_CONTACT`.
- **Wikipedia und Last.fm:** Texte unter CC BY-SA. Die App nennt Quelle und Lizenz.
- **OpenRouter:** erhält das verkleinerte Foto ohne Metadaten sowie Interpret, Titel und Eckdaten für Beschreibungen und die Suche nach Shops. Die Websuche führt Exa im Auftrag von OpenRouter aus. Keine Angaben zu Benutzern, auch nicht `API_CONTACT`.

## Entwicklung

Rust 1.94 oder neuer, Node.js 22.22.2 oder neuer, dazu einmalig:

```sh
cargo install sqlx-cli --version 0.9.1 --locked --no-default-features --features sqlite
(cd frontend && npm ci)
```

| Befehl | Zweck |
| --- | --- |
| `scripts/check.sh` | Alle Prüfungen: rustfmt, Clippy, SQL-Abfragen, Rust-Tests, ESLint, Vitest, TypeScript und Build. Mit `backend` oder `frontend` nur ein Teil |
| `scripts/sqlx.sh prepare` | Aktualisiert `.sqlx`, nötig nach jeder Änderung an SQL oder Migrationen |
| `cargo test` | Schreibt auch die TypeScript-Typen der API nach `frontend/src/api/generated` |
| `docker build -t vinyl-verwaltung .` | Baut das Image |

**Version:** Die Nummer steht in `backend/Cargo.toml` und `frontend/package.json`, die Änderungen stehen in [CHANGELOG.md](CHANGELOG.md). `scripts/check.sh` schlägt fehl, wenn die drei nicht zusammenpassen. In Klammern zeigt die Seite «Konto» den Commit, aus dem das Image gebaut ist.

**Ausprobieren ohne Zugangsdaten:** Dieser Befehl startet die App auf <http://localhost:8080> mit erfundenen Platten und Attrappen für alle Dienste, auch für die Anmeldung:

```sh
(cd frontend && npm run build) && cargo test --test api demo -- --ignored
```

Aufbau: `backend/` enthält den Server (Axum, SQLx), `frontend/` die Oberfläche (React, Vite). Der Build bettet die Oberfläche in das Programm ein. Woher die Testdaten stammen, steht in [backend/tests/fixtures/README.md](backend/tests/fixtures/README.md).

### Bekannte Meldungen von `cargo audit`

Stand 28.12.2026:

- `rsa` (RUSTSEC-2023-0071): Die Lücke betrifft Berechnungen mit einem privaten Schlüssel. Die App hat keinen, sie prüft nur Signaturen von Microsoft mit dem öffentlichen Schlüssel. Das Paket kommt über `openidconnect`, dessen Version 4.1.0 die korrigierte Fassung noch nicht verwendet.
- `chrono` und `chrono-tz` werden nicht mehr gepflegt. Eine Lücke ist nicht gemeldet. `openidconnect` und `sqlx` brauchen `chrono` ebenfalls, ein Wechsel ist erst mit ihnen sinnvoll.

## Abweichungen von den Anforderungen

- `LASTFM_API_KEY` ist freiwillig, weil Wikipedia ohne Schlüssel auskommt.
- `API_CONTACT` ist neu, weil MusicBrainz und Wikimedia eine Kontaktangabe erwarten.
- Beschreibungen kommen zuerst von der deutschen Wikipedia, dann von Last.fm, dann von der englischen Wikipedia, zuletzt von der KI. Die KI schreibt nur, wenn keine der Quellen vorübergehend ausgefallen ist.
- «Nach Titel oder Genre suchen» ist ein zusätzlicher Weg zum Hinzufügen, für Platten ohne Barcode und ohne Kamera.
- Die Suche nur mit Genre oder Jahr zeigt Alben von Discogs, 50 pro Seite. Discogs legt ein Album erst an, wenn es mehrere Pressungen hat. Alben mit einer einzigen Pressung fehlen deshalb in dieser Liste, mit Interpret oder Titel findet man sie. Ohne Jahr verlangt die App die neuesten zuerst. Diese Sortierung steht nicht in der Dokumentation von Discogs, `check-sources` zeigt beim ersten Album das Jahr.
- «Jetzt kaufen» auf der Wunschliste ist neu. Die Websuche von OpenRouter («server tools») ist laut Anbieter noch in der Beta-Phase.
- Die Testdaten («Fixtures») sind nur zum Teil aufgezeichnete Antworten, weil die Dienste bei der Entwicklung nicht erreichbar waren. MusicBrainz, Wikipedia, OpenRouter und zwei Dateien von Discogs sind von Hand geschrieben, Last.fm ist aus XML umgewandelt. `check-sources` prüft die echten Dienste.
- Von Hand erfasste Platten stehen im gemeinsamen Katalog. Wer angemeldet ist und die Nummer kennt, kann Titel, Titelliste und Cover abrufen, aber nicht sehen, wem die Platte gehört. Kaufangaben und Notizen bleiben privat.
- Den Shop wählt man aus einer Liste der bisherigen Einträge statt mit Autovervollständigung, weil Telefone deren Vorschläge kaum zeigen. Ein Shop verschwindet aus der Liste, sobald keine Platte ihn mehr nennt.
- Cover liegen in zwei Grössen vor, damit Listen auf dem Telefon schneller laden.

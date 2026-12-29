//! The app with invented records and stand-ins for all services, for trying out the interface:
//!
//! ```sh
//! (cd frontend && npm run build) && cargo test --test api demo -- --ignored
//! ```
//!
//! Then open <http://localhost:8080> and sign in. No password is needed and nothing leaves the
//! computer. The data is gone when the server stops.

use std::{cmp::Reverse, collections::HashMap, io::Cursor};

use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};

use crate::support::{Browser, Reply, TestApp, entra::ANNA};

#[tokio::test]
#[ignore = "runs until it is stopped"]
async fn demo() {
    let vars = [("APP_URL", "http://localhost:8080")];
    let app = TestApp::start_with(&vars).await;
    for (id, album) in (1..).zip(ALBUMS) {
        know(&app, id, album);
    }
    app.services.discogs.on("/database/search", |request| {
        let is_nirvana = request
            .query
            .values()
            .any(|v| v == "602547378781" || v.to_lowercase().contains("nirvana"));
        Reply::ok(
            if request.query.get("type").is_some_and(|v| v == "master") {
                browse(&request.query)
            } else if is_nirvana {
                include_str!("../fixtures/discogs/search_barcode.json")
                    .replace("img.discogs.com", "i.discogs.com")
            } else {
                r#"{"pagination":{"page":1,"pages":1,"items":0,"per_page":100},"results":[]}"#
                    .to_owned()
            },
        )
    });
    app.services.wikipedia.reply("/de", article());
    app.services.openrouter.on("/chat/completions", |request| {
        let is_search = String::from_utf8_lossy(&request.body).contains("openrouter:web_search");
        Reply::ok(if is_search {
            include_str!("../fixtures/openrouter/shops.json")
        } else {
            include_str!("../fixtures/openrouter/recognition.json")
        })
    });

    let session = app.login(ANNA).await;
    for (id, album) in (1..).zip(ALBUMS) {
        // Every instance counts the writes of a user for itself.
        let mut anna = session.clone();
        anna.router = app.restart_with(&vars).await.router;
        own(&mut anna, id, album).await;
    }

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap();
    println!("Open http://localhost:8080");
    axum::serve(listener, app.router.clone()).await.unwrap();
}

/// Artist, title, year, country, label, genre, style, whether it is only wished for.
type Album = (
    &'static str,
    &'static str,
    u16,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
);

const ALBUMS: &[Album] = &[
    (
        "Die Nachtfalter",
        "Licht aus",
        1981,
        "Switzerland",
        "Limmat",
        "Rock",
        "New Wave",
        false,
    ),
    (
        "Marta Quell",
        "Unter dem Eis",
        1974,
        "Germany",
        "Nordton",
        "Jazz",
        "Fusion",
        false,
    ),
    (
        "The Paper Lanterns",
        "Slow Ferry",
        1969,
        "UK",
        "Harbour",
        "Rock",
        "Psychedelic Rock",
        false,
    ),
    (
        "Orkestra Delmar",
        "Noches de Sal",
        1977,
        "Spain",
        "Costa",
        "Latin",
        "Salsa",
        false,
    ),
    (
        "Kaltfront Ost",
        "Betonherz",
        1983,
        "Germany",
        "Nordton",
        "Electronic",
        "Minimal",
        false,
    ),
    (
        "Lucille Avery",
        "Blue Porch",
        1962,
        "US",
        "Magnolia",
        "Jazz",
        "Vocal",
        false,
    ),
    (
        "Senn & Söhne",
        "Alpsegen",
        1979,
        "Switzerland",
        "Limmat",
        "Folk, World, & Country",
        "Volksmusik",
        false,
    ),
    (
        "Velvet Parade",
        "Glitterstaub",
        1973,
        "UK",
        "Harbour",
        "Rock",
        "Glam",
        false,
    ),
    (
        "Tomoko Arai",
        "Rain Study",
        1986,
        "Japan",
        "Shiro",
        "Electronic",
        "Ambient",
        false,
    ),
    (
        "Quartett Bellevue",
        "Streichquartette",
        1965,
        "Switzerland",
        "Tonhalle",
        "Classical",
        "Romantic",
        false,
    ),
    (
        "Grand Central Five",
        "Night Shift",
        1959,
        "US",
        "Magnolia",
        "Jazz",
        "Hard Bop",
        false,
    ),
    (
        "Paloma Reyes",
        "Espejo",
        2019,
        "Mexico",
        "Costa",
        "Pop",
        "Ballad",
        false,
    ),
    (
        "Dubstation 9",
        "Echo Room",
        1978,
        "Jamaica",
        "Kingsway",
        "Reggae",
        "Dub",
        false,
    ),
    (
        "The Fold",
        "Paper Planes",
        1994,
        "US",
        "Lo-Fi Union",
        "Rock",
        "Indie Rock",
        false,
    ),
    (
        "Mira Holm",
        "Fjordlys",
        2008,
        "Norway",
        "Shiro",
        "Folk, World, & Country",
        "Folk",
        false,
    ),
    (
        "Soul Department",
        "Overtime",
        1971,
        "US",
        "Magnolia",
        "Funk / Soul",
        "Soul",
        false,
    ),
    (
        "Zürisee Kollektiv",
        "Seeüberquerung",
        2022,
        "Switzerland",
        "Limmat",
        "Electronic",
        "House",
        false,
    ),
    (
        "Anton Weiler",
        "Winterreise",
        1958,
        "Austria",
        "Tonhalle",
        "Classical",
        "Lied",
        true,
    ),
    (
        "Kid Meridian",
        "Block Letters",
        1991,
        "US",
        "Lo-Fi Union",
        "Hip Hop",
        "Boom Bap",
        true,
    ),
];

const SHOPS: [&str; 4] = [
    "Rillenladen",
    "Flohmarkt Bürkliplatz",
    "Discogs",
    "Plattenkiste",
];

/// Teaches the stand-in for Discogs an album with a drawn cover.
fn know(app: &TestApp, id: u32, album: &Album) {
    let (artist, title, year, country, label, genre, style, _) = album;
    let cover = format!("/cover-{id}.jpg");
    app.services
        .images
        .on(&cover, move |_| Reply::ok(draw_cover(id)));
    let tracks: Vec<_> = ["A1", "A2", "A3", "A4", "B1", "B2", "B3"]
        .iter()
        .enumerate()
        .map(|(n, position)| {
            let name = format!("{} {}", ["Auftakt", "Zwischenspiel", "Nachtstück", "Finale"][n % 4], n + 1);
            json!({ "position": position, "type_": "track", "title": name, "duration": format!("{}:{:02}", 3 + n % 3, n * 7) })
        })
        .collect();
    let release = json!({
        "id": id, "master_id": 9000 + id, "title": title, "year": year, "country": country,
        "artists": [{ "name": artist, "anv": "", "join": "" }],
        "labels": [{ "name": label, "catno": format!("{} {}", &label[..2].to_uppercase(), 1000 + id * 37) }],
        "formats": [{ "name": "Vinyl", "qty": "1", "descriptions": ["LP", "Album"] }],
        "genres": [genre], "styles": [style], "identifiers": [], "tracklist": tracks,
        "images": [{ "type": "primary", "uri": format!("{}{cover}", app.services.images.url) }],
        "uri": format!("https://www.discogs.com/release/{id}"),
    });
    app.services
        .discogs
        .reply(&format!("/releases/{id}"), release.to_string());
    app.services.discogs.reply(
        &format!("/marketplace/stats/{id}"),
        json!({ "num_for_sale": 2 * id, "lowest_price": { "currency": "CHF", "value": 24.5 }, "blocked_from_sale": false }).to_string(),
    );
}

/// The albums of a genre or a year, newest first, in short pages.
fn browse(query: &HashMap<String, String>) -> String {
    const PAGE: usize = 3;
    let is_wanted = |name: &str, value: &str| query.get(name).is_none_or(|v| v == value);
    let mut found: Vec<_> = (1..)
        .zip(ALBUMS)
        .filter(|(_, album)| is_wanted("genre", album.5) && is_wanted("year", &album.2.to_string()))
        .collect();
    found.sort_by_key(|(_, album)| Reverse(album.2));
    let page: usize = query["page"].parse().unwrap();
    let results: Vec<_> = found
        .iter()
        .skip((page - 1) * PAGE)
        .take(PAGE)
        .map(|(id, album)| {
            json!({
                "id": 9000 + id, "master_id": 9000 + id, "type": "master",
                "title": format!("{} - {}", album.0, album.1), "year": album.2.to_string(),
            })
        })
        .collect();
    let pages = found.len().div_ceil(PAGE);
    json!({ "pagination": { "page": page, "pages": pages }, "results": results }).to_string()
}

async fn own(browser: &mut Browser, id: u32, album: &Album) {
    let input = json!({ "source": "discogs", "id": id.to_string() });
    let release = browser.post("/api/releases/import", input).await.ok()["id"]
        .as_i64()
        .unwrap();
    if album.7 {
        browser
            .post(
                "/api/wishlist",
                json!({ "release_id": release, "notes": "Nur mit Beilage" }),
            )
            .await
            .ok();
        return;
    }
    let grades = ["NM", "VG+", "VG", "G+"];
    let n = id as usize;
    let purchase = json!({
        "purchase_date": format!("202{}-{:02}-{:02}", 3 + n % 4, 1 + n * 5 % 11, 1 + n * 7 % 28),
        "shop": SHOPS[n % 4],
        "price_cents": (!n.is_multiple_of(5)).then_some(1500 + n * 370 % 4000),
        "currency": if n.is_multiple_of(6) { "EUR" } else { "CHF" },
        "media_condition": grades[n % 4],
        "sleeve_condition": grades[(n + 1) % 4],
        "notes": Value::Null,
    });
    browser.add(release, purchase).await;
}

/// Rings and stripes in colours that depend on the number.
fn draw_cover(seed: u32) -> Vec<u8> {
    const SIZE: u32 = 600;
    let color = |n: u32| {
        let hue = |shift: u32| 40 + (seed * 83 + n * 61 + shift) % 190;
        #[allow(clippy::cast_possible_truncation)]
        Rgb([hue(0) as u8, hue(70) as u8, hue(140) as u8])
    };
    let image = RgbImage::from_fn(SIZE, SIZE, |x, y| {
        let (dx, dy) = (x.abs_diff(SIZE / 2), y.abs_diff(SIZE / 2));
        let shape = match seed % 4 {
            0 => (dx * dx + dy * dy).isqrt() / 60,
            1 => (x + y) / 150,
            2 => dx.max(dy) / 50,
            _ => (x / 150 + y / 150) % 3,
        };
        color(shape)
    });
    let mut jpeg = Cursor::new(Vec::new());
    image.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
    jpeg.into_inner()
}

fn article() -> String {
    json!({ "query": { "pages": [{
        "title": "Nirvana (Album)", "index": 1, "fullurl": "https://de.wikipedia.org/wiki/Nirvana_(Album)",
        "extract": "Nirvana ist ein Kompilationsalbum der US-amerikanischen Band Nirvana. Es erschien am 29. Oktober 2002.",
    }]}})
    .to_string()
}

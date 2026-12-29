use serde_json::{Value, json};

use super::*;
use crate::sources::testing::{MockService, Reply};

const PATH: &str = "/chat/completions";
const RECOGNITION: &str = include_str!("../../tests/fixtures/openrouter/recognition.json");

async fn client(service: &MockService) -> OpenRouter {
    let (http, config) = service.setup().await;
    OpenRouter::new(&http, &config).unwrap()
}

/// The fixture with another text of the model.
fn answering(content: &str) -> String {
    let mut answer: Value = serde_json::from_str(RECOGNITION).unwrap();
    answer["choices"][0]["message"]["content"] = json!(content);
    answer.to_string()
}

#[tokio::test]
async fn sends_the_photo_with_a_strict_schema() {
    let service = MockService::start().await;
    service.reply(PATH, RECOGNITION);
    let completion = client(&service).await.recognize(b"jpeg").await.unwrap();
    assert_eq!(
        completion.usage,
        Usage {
            prompt_tokens: 1402,
            completion_tokens: 61
        }
    );
    let recognition = completion.answer.unwrap();
    assert_eq!(recognition.artist.as_deref(), Some("Nirvana"));
    assert_eq!(recognition.catalog_number.as_deref(), Some("B0023396-01"));

    let requests = service.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].headers["authorization"],
        "Bearer openrouter-key"
    );
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["model"], "vendor/vision-model");
    let schema = &body["response_format"]["json_schema"];
    assert_eq!(schema["strict"], true);
    assert_eq!(schema["schema"]["additionalProperties"], false);
    let mut required: Vec<_> = schema["schema"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    required.sort_unstable();
    assert_eq!(
        required,
        [
            "artist",
            "catalog_number",
            "confidence",
            "label",
            "title",
            "visible_text"
        ]
    );
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/jpeg;base64,anBlZw=="
    );
    assert_eq!(
        body["provider"],
        json!({ "require_parameters": true, "data_collection": "deny" })
    );
}

#[tokio::test]
async fn treats_empty_fields_as_unknown() {
    let service = MockService::start().await;
    service.reply(PATH, answering(r#"{"artist":" ","title":"","label":"","catalog_number":"","visible_text":"","confidence":0}"#));
    let recognition = client(&service)
        .await
        .recognize(b"jpeg")
        .await
        .unwrap()
        .answer
        .unwrap();
    assert_eq!((recognition.artist, recognition.title), (None, None));
}

#[tokio::test]
async fn rejects_every_deviation_from_the_schema() {
    let service = MockService::start().await;
    let client = client(&service).await;
    let long = format!(
        r#"{{"artist":"{}","title":"","label":"","catalog_number":"","visible_text":"","confidence":1}}"#,
        "x".repeat(201)
    );
    for content in [
        "Das ist Nirvana.",
        "",
        "```json\n{}\n```",
        r#"{"artist":"Nirvana"}"#,
        r#"{"artist":"a","title":"b","label":"","catalog_number":"","visible_text":"","confidence":94}"#,
        r#"{"artist":"a","title":"b","label":"","catalog_number":"","visible_text":"","confidence":"high"}"#,
        r#"{"artist":"a","title":"b","label":"","catalog_number":"","visible_text":"","confidence":1,"genre":"Rock"}"#,
        r#"{"artist":["a"],"title":"b","label":"","catalog_number":"","visible_text":"","confidence":1}"#,
        &long,
    ] {
        service.reply(PATH, answering(content));
        let completion = client.recognize(b"jpeg").await.unwrap();
        assert!(completion.answer.is_err(), "{content}");
        assert_eq!(completion.usage.prompt_tokens, 1402);
    }
}

#[tokio::test]
async fn notices_cut_off_and_refused_answers() {
    let service = MockService::start().await;
    let client = client(&service).await;
    for answer in [
        RECOGNITION.replace(r#""finish_reason": "stop""#, r#""finish_reason": "length""#),
        r#"{"choices":[{"finish_reason":"stop","message":{"content":null,"refusal":"No."}}]}"#
            .to_owned(),
        r#"{"choices":[]}"#.to_owned(),
    ] {
        service.reply(PATH, answer);
        assert!(client.recognize(b"jpeg").await.unwrap().answer.is_err());
    }
}

#[tokio::test]
async fn distinguishes_the_kinds_of_errors() {
    let service = MockService::start().await;
    let client = client(&service).await;
    let error = r#"{"error":{"code":0,"message":"No endpoints found"}}"#;
    for (status, expected, calls) in [
        (401, "OpenRouter rejected the credentials", 1),
        (
            402,
            "OpenRouter rejected the request: status 402 Payment Required: No endpoints found",
            1,
        ),
        (
            404,
            "OpenRouter rejected the request: status 404 Not Found: No endpoints found",
            1,
        ),
        (429, "OpenRouter is busy", 2),
        (
            500,
            "OpenRouter failed: status 500 Internal Server Error: No endpoints found",
            1,
        ),
    ] {
        let before = service.requests().len();
        service.reply_in_turn(PATH, vec![Reply::status(status, error)]);
        assert_eq!(
            client.recognize(b"jpeg").await.unwrap_err().to_string(),
            expected
        );
        assert_eq!(service.requests().len() - before, calls);
    }
    // Some errors come with status 200.
    service.reply(PATH, error);
    assert_eq!(
        client.recognize(b"jpeg").await.unwrap_err().to_string(),
        "OpenRouter failed: No endpoints found"
    );
}

#[tokio::test]
async fn repeats_once_when_the_service_is_busy() {
    let service = MockService::start().await;
    service.reply_in_turn(PATH, vec![Reply::status(429, "{}"), Reply::ok(RECOGNITION)]);
    assert!(
        client(&service)
            .await
            .recognize(b"jpeg")
            .await
            .unwrap()
            .answer
            .is_ok()
    );
}

#[tokio::test]
async fn describes_only_from_the_given_facts() {
    let service = MockService::start().await;
    service.reply(
        PATH,
        include_str!("../../tests/fixtures/openrouter/description.json"),
    );
    let genres = ["Rock".to_owned()];
    let facts = Facts {
        artist: "Nirvana",
        title: "Nirvana",
        year: Some(2015),
        country: None,
        label: Some("DGC"),
        format: None,
        genres: &genres,
        styles: &[],
        tracks: vec!["Lithium"],
    };
    let text = client(&service)
        .await
        .describe(&facts)
        .await
        .unwrap()
        .answer
        .unwrap();
    assert!(text.ends_with("Auf weissem Grund."), "{text}");

    let body: Value = serde_json::from_slice(&service.requests()[0].body).unwrap();
    let sent: Value =
        serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(sent["tracks"], json!(["Lithium"]));
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("ausschliesslich")
    );
}

const EIS: WantedRecord<'_> = WantedRecord {
    artist: "Marta Quell",
    title: "Unter dem Eis",
    label: Some("Nordton"),
    catalog_number: None,
};

/// Shops from an answer with this text and these search results.
async fn find_shops(text: &str, found: &[&str]) -> std::result::Result<Vec<Shop>, Malformed> {
    let service = MockService::start().await;
    let mut answer: Value = serde_json::from_str(&answering(text)).unwrap();
    let annotations = found.iter().map(|url| {
        json!({ "type": "url_citation", "url_citation": { "url": url, "title": "", "start_index": 0, "end_index": 0 } })
    });
    answer["choices"][0]["message"]["annotations"] = annotations.collect();
    service.reply(PATH, answer.to_string());
    client(&service)
        .await
        .find_shops(&EIS)
        .await
        .unwrap()
        .answer
}

fn names(shops: &[Shop]) -> Vec<&str> {
    shops.iter().map(|shop| &*shop.name).collect()
}

#[tokio::test]
async fn searches_the_web_for_shops() {
    let service = MockService::start().await;
    service.reply(
        PATH,
        include_str!("../../tests/fixtures/openrouter/shops.json"),
    );
    let completion = client(&service).await.find_shops(&EIS).await.unwrap();
    assert_eq!(completion.usage.prompt_tokens, 6120);
    let shop = |name: &str, url: &str| Shop {
        name: name.to_owned(),
        url: url.to_owned(),
        is_confirmed: true,
    };
    assert_eq!(
        completion.answer.unwrap(),
        [
            shop(
                "Rillenladen",
                "https://www.rillenladen.example/lp/unter-dem-eis"
            ),
            shop(
                "Plattenkiste",
                "https://plattenkiste.example/artikel?id=4711"
            ),
        ]
    );

    let body: Value = serde_json::from_slice(&service.requests()[0].body).unwrap();
    assert_eq!(body["tools"][0]["type"], "openrouter:web_search");
    assert_eq!(body["tools"][0]["parameters"]["max_uses"], 2);
    assert!(body.get("response_format").is_none());
    assert_eq!(body["provider"]["data_collection"], "deny");
    assert_eq!(
        serde_json::from_str::<Value>(body["messages"][1]["content"].as_str().unwrap()).unwrap(),
        json!({ "artist": "Marta Quell", "title": "Unter dem Eis", "label": "Nordton", "catalog_number": null })
    );
}

#[tokio::test]
async fn drops_shops_that_the_search_did_not_find() {
    let text = r#"{"shops":[
        {"name":"Echt","url":"https://echt.example/eis/"},
        {"name":"Erfunden","url":"https://erfunden.example/eis"},
        {"name":"Falsche Seite","url":"https://www.andere.example/geraten"}
    ]}"#;
    let found = [
        "https://www.echt.example/eis",
        "https://andere.example/richtig",
    ];
    let shops = find_shops(text, &found).await.unwrap();
    assert_eq!(names(&shops), ["Echt"]);
    assert!(shops[0].is_confirmed);

    // Without search results nothing can be compared.
    let shops = find_shops(text, &[]).await.unwrap();
    assert_eq!(names(&shops), ["Echt", "Erfunden", "Falsche Seite"]);
    assert!(shops.iter().all(|shop| !shop.is_confirmed));
}

#[tokio::test]
async fn links_only_to_public_pages_and_once_per_shop() {
    let text = r#"{"shops":[
        {"name":"Skript","url":"javascript:alert(1)"},
        {"name":"Datei","url":"file:///etc/passwd"},
        {"name":"Im Haus","url":"http://192.168.1.1/admin"},
        {"name":"Lokal","url":"http://localhost/"},
        {"name":"Getarnt","url":"https://echt.example@boese.example/"},
        {"name":"Discogs","url":"https://www.discogs.com/sell/release/1"},
        {"name":"","url":"https://www.laden.example/a"},
        {"name":"Laden","url":"https://laden.example/b"}
    ]}"#;
    let shops = find_shops(text, &[]).await.unwrap();
    assert_eq!(names(&shops), ["laden.example"]);
}

#[tokio::test]
async fn understands_shops_with_text_around_them() {
    let text = "Hier die Liste:\n```json\n{\"shops\": []}\n```";
    assert_eq!(find_shops(text, &[]).await.unwrap(), []);
    for text in ["Ich habe nichts gefunden.", "} {", r#"{"laeden":[]}"#] {
        find_shops(text, &[]).await.unwrap_err();
    }
}

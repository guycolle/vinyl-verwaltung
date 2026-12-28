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

use crate::anki::types::{CurrentCard, DeckStat};
use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::PathBuf;

pub trait AnkiClient {
    fn version(&self) -> Result<u32>;
    fn deck_stats(&self) -> Result<Vec<DeckStat>>;
    fn gui_deck_review(&self, name: &str) -> Result<bool>;
    fn gui_current_card(&self) -> Result<Option<CurrentCard>>;
    fn gui_show_answer(&self) -> Result<bool>;
    fn gui_answer_card(&self, ease: u8) -> Result<bool>;
    fn gui_undo(&self) -> Result<bool>;
    fn suspend(&self, card_ids: &[i64]) -> Result<bool>;
    fn media_dir(&self) -> Result<PathBuf>;
}

pub struct HttpAnkiClient {
    url: String,
    agent: ureq::Agent,
}

impl HttpAnkiClient {
    pub fn new(url: impl Into<String>) -> Self {
        HttpAnkiClient {
            url: url.into(),
            agent: ureq::Agent::new_with_defaults(),
        }
    }

    fn invoke<T: DeserializeOwned>(&self, action: &str, params: Value) -> Result<T> {
        let body = json!({ "action": action, "version": 6, "params": params });
        let resp: Value = self
            .agent
            .post(self.url.as_str())
            .send_json(body)
            .map_err(|_| Error::Unreachable(self.url.clone()))?
            .body_mut()
            .read_json()
            .map_err(|e| Error::BadResponse(e.to_string()))?;

        if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
            return Err(Error::AnkiConnect(err.to_string()));
        }
        let result = resp
            .get("result")
            .cloned()
            .ok_or_else(|| Error::BadResponse("missing result field".into()))?;
        serde_json::from_value(result).map_err(|e| Error::BadResponse(e.to_string()))
    }
}

impl AnkiClient for HttpAnkiClient {
    fn version(&self) -> Result<u32> {
        self.invoke("version", json!({}))
    }

    fn deck_stats(&self) -> Result<Vec<DeckStat>> {
        use std::collections::BTreeMap;
        let names: BTreeMap<String, i64> = self.invoke("deckNamesAndIds", json!({}))?;
        let deck_names: Vec<&String> = names.keys().collect();
        // getDeckStats returns a map keyed by deck id -> stat object.
        let stats: BTreeMap<String, DeckStat> =
            self.invoke("getDeckStats", json!({ "decks": deck_names }))?;
        Ok(stats.into_values().collect())
    }

    fn gui_deck_review(&self, name: &str) -> Result<bool> {
        self.invoke("guiDeckReview", json!({ "name": name }))
    }

    fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
        self.invoke("guiCurrentCard", json!({}))
    }

    fn gui_show_answer(&self) -> Result<bool> {
        self.invoke("guiShowAnswer", json!({}))
    }

    fn gui_answer_card(&self, ease: u8) -> Result<bool> {
        self.invoke("guiAnswerCard", json!({ "ease": ease }))
    }

    fn gui_undo(&self) -> Result<bool> {
        self.invoke("guiUndo", json!({}))
    }

    fn suspend(&self, card_ids: &[i64]) -> Result<bool> {
        self.invoke("suspend", json!({ "cards": card_ids }))
    }

    fn media_dir(&self) -> Result<PathBuf> {
        let p: String = self.invoke("getMediaDirPath", json!({}))?;
        Ok(PathBuf::from(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;

    #[test]
    fn version_parses_result() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"version","version":6}"#);
            then.status(200)
                .json_body(json!({"result": 6, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert_eq!(client.version().unwrap(), 6);
        m.assert();
    }

    #[test]
    fn nonnull_error_becomes_err() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST);
            then.status(200)
                .json_body(json!({"result": null, "error": "boom"}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        match client.version() {
            Err(Error::AnkiConnect(msg)) => assert_eq!(msg, "boom"),
            other => panic!("expected AnkiConnect error, got {other:?}"),
        }
    }

    #[test]
    fn gui_current_card_null_is_none() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiCurrentCard"}"#);
            then.status(200)
                .json_body(json!({"result": null, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert!(client.gui_current_card().unwrap().is_none());
    }

    #[test]
    fn gui_current_card_parses_card() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiCurrentCard"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "cardId": 42,
                    "question": "<p>Q</p>",
                    "answer": "<p>A</p>",
                    "deckName": "Spanish",
                    "buttons": [1, 2, 3],
                    "nextReviews": ["<1m", "<10m", "1d"]
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let card = client.gui_current_card().unwrap().unwrap();
        assert_eq!(card.card_id, 42);
        assert_eq!(card.deck_name, "Spanish");
        assert_eq!(card.next_reviews, vec!["<1m", "<10m", "1d"]);
    }

    #[test]
    fn gui_current_card_parses_fields_map() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiCurrentCard"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "cardId": 7,
                    "question": "<p>Q</p>",
                    "answer": "<p>A</p>",
                    "deckName": "Deck",
                    "modelName": "Typing",
                    "buttons": [1, 2, 3],
                    "nextReviews": ["<1m", "1d", "4d"],
                    "fields": {
                        "Answer": {"value": "algorithm", "order": 1}
                    }
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let card = client.gui_current_card().unwrap().unwrap();
        assert_eq!(card.model_name, "Typing");
        assert_eq!(card.fields.get("Answer").unwrap().value, "algorithm");
    }

    #[test]
    fn deck_stats_maps_two_calls() {
        let server = MockServer::start();
        let names_mock = server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"deckNamesAndIds"}"#);
            then.status(200).json_body(json!({
                "result": {"Spanish": 1, "French": 2},
                "error": null
            }));
        });
        let stats_mock = server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"getDeckStats"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "1": {"name": "Spanish", "new_count": 1, "learn_count": 0, "review_count": 2},
                    "2": {"name": "French", "new_count": 0, "learn_count": 1, "review_count": 0}
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let mut stats = client.deck_stats().unwrap();
        stats.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(stats.len(), 2);
        assert_eq!(stats[0].name, "French");
        assert_eq!(stats[0].learn_count, 1);
        assert_eq!(stats[0].total(), 1);
        assert_eq!(stats[1].name, "Spanish");
        assert_eq!(stats[1].new_count, 1);
        assert_eq!(stats[1].review_count, 2);
        names_mock.assert();
        stats_mock.assert();
    }

    #[test]
    fn gui_answer_card_sends_ease() {
        let server = MockServer::start();
        let m = server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiAnswerCard","params":{"ease":3}}"#);
            then.status(200)
                .json_body(json!({"result": true, "error": null}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert!(client.gui_answer_card(3).unwrap());
        m.assert();
    }
}

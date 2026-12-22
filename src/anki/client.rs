use crate::anki::types::{CardInfo, CurrentCard, DeckStat};
use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

pub trait AnkiClient {
    fn version(&self) -> Result<u32>;
    fn deck_stats(&self) -> Result<Vec<DeckStat>>;
    fn gui_deck_review(&self, name: &str) -> Result<bool>;
    fn gui_current_card(&self) -> Result<Option<CurrentCard>>;
    /// Like `gui_current_card`, but tolerant of the brief window right after
    /// `gui_deck_review`: Anki enters review and returns `true` before it has
    /// finished asynchronously fetching the first card, during which
    /// `guiCurrentCard` reports "not currently active" (mapped to `None`).
    /// Polls until a card appears, or returns `None` once the deck has stayed
    /// empty for the whole budget (a genuinely empty / daily-limit-capped deck).
    fn wait_for_current_card(&self) -> Result<Option<CurrentCard>>;
    fn gui_show_answer(&self) -> Result<bool>;
    fn gui_answer_card(&self, ease: u8) -> Result<bool>;
    fn gui_undo(&self) -> Result<bool>;
    /// Has Anki replay the audio of the side it is showing. Anki plays it
    /// itself, so a replay restarts the clip its own autoplay began instead of
    /// sounding on top of it.
    fn gui_play_audio(&self) -> Result<bool>;
    /// Card ordinals for `card_ids`. Needed only for `{{type:cloze:Field}}`
    /// cards, where the typed answer must be compared against the one cloze
    /// deletion this card tests; `guiCurrentCard` reports no ordinal.
    fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>>;
    /// Returns Anki's own window to the deck browser, so the desktop UI does
    /// not sit on a card tanki has already navigated away from.
    fn gui_deck_browser(&self) -> Result<bool>;
    fn suspend(&self, card_ids: &[i64]) -> Result<bool>;
    fn media_dir(&self) -> Result<PathBuf>;
}

/// Poll `fetch` until it yields a card or `budget` elapses, sleeping `step`
/// between empty results. Extracted from `wait_for_current_card` so the retry
/// logic is unit-testable without real HTTP or long sleeps.
fn poll_current_card<F>(
    mut fetch: F,
    budget: Duration,
    step: Duration,
) -> Result<Option<CurrentCard>>
where
    F: FnMut() -> Result<Option<CurrentCard>>,
{
    let mut waited = Duration::ZERO;
    loop {
        if let Some(card) = fetch()? {
            return Ok(Some(card));
        }
        if waited >= budget {
            return Ok(None);
        }
        std::thread::sleep(step);
        waited += step;
    }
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
        // `getDeckStats` reports each deck's own short name (e.g.
        // "Good Posture"), not the "Parent::Child" path `guiDeckReview` and
        // the top-level picker filter both require. `deckNamesAndIds`
        // returns the qualified names keyed the other way around, so cross
        // them by id to recover the qualified name for every deck.
        let names: BTreeMap<String, i64> = self.invoke("deckNamesAndIds", json!({}))?;
        let qualified_by_id: BTreeMap<i64, &String> =
            names.iter().map(|(name, id)| (*id, name)).collect();
        // Anki's due tree hides the built-in "Default" deck while it is
        // empty, and AnkiConnect fails the whole `getDeckStats` call with
        // "Deck counts unavailable." if asked about a deck missing from it.
        let default_in_use = match names.get("Default") {
            Some(_) => {
                let cards: Vec<i64> =
                    self.invoke("findCards", json!({ "query": "deck:Default" }))?;
                !cards.is_empty()
            }
            None => false,
        };
        let deck_names: Vec<&String> = names
            .keys()
            .filter(|name| default_in_use || name.as_str() != "Default")
            .collect();
        // getDeckStats returns a map keyed by deck id -> stat object.
        let stats: BTreeMap<String, DeckStat> =
            self.invoke("getDeckStats", json!({ "decks": deck_names }))?;
        Ok(stats
            .into_values()
            .map(|mut stat| {
                if let Some(qualified) = qualified_by_id.get(&stat.deck_id) {
                    stat.name = (*qualified).clone();
                }
                stat
            })
            .collect())
    }

    fn gui_deck_review(&self, name: &str) -> Result<bool> {
        self.invoke("guiDeckReview", json!({ "name": name }))
    }

    fn gui_current_card(&self) -> Result<Option<CurrentCard>> {
        // AnkiConnect raises "Gui review is not currently active." instead of
        // returning null when the reviewer has no active card (e.g. right
        // after guiDeckReview on a deck whose due cards are all suppressed by
        // daily limits, or a finished deck). Map that back to `None` so the
        // review loop skips the deck / finishes rather than crashing.
        match self.invoke("guiCurrentCard", json!({})) {
            Err(Error::AnkiConnect(msg)) if msg.contains("review is not currently active") => {
                Ok(None)
            }
            other => other,
        }
    }

    fn wait_for_current_card(&self) -> Result<Option<CurrentCard>> {
        // 500ms comfortably covers Anki's async first-card fetch on a cold
        // reviewer; a warm one returns on the first poll with no sleep.
        poll_current_card(
            || self.gui_current_card(),
            Duration::from_millis(500),
            Duration::from_millis(25),
        )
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

    fn gui_play_audio(&self) -> Result<bool> {
        self.invoke("guiPlayAudio", json!({}))
    }

    fn cards_info(&self, card_ids: &[i64]) -> Result<Vec<CardInfo>> {
        self.invoke("cardsInfo", json!({ "cards": card_ids }))
    }

    fn gui_deck_browser(&self) -> Result<bool> {
        self.invoke("guiDeckBrowser", json!({}))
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
    fn gui_current_card_review_inactive_is_none() {
        // AnkiConnect raises this error (rather than returning null) when the
        // reviewer has no active card -- e.g. right after guiDeckReview on a
        // deck whose due cards are all suppressed by daily limits, or a
        // finished deck. Treat it as "no current card" so the review loop can
        // skip the deck / finish instead of crashing to Screen::Error.
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"guiCurrentCard"}"#);
            then.status(200)
                .json_body(json!({"result": null, "error": "Gui review is not currently active."}));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        assert!(client.gui_current_card().unwrap().is_none());
    }

    fn dummy_card() -> CurrentCard {
        serde_json::from_value(json!({
            "cardId": 1, "question": "<p>Q</p>", "answer": "<p>A</p>",
            "deckName": "D", "buttons": [1, 2, 3], "nextReviews": ["1m", "10m", "1d"]
        }))
        .unwrap()
    }

    #[test]
    fn poll_returns_card_that_appears_after_empty_reads() {
        // Simulates guiDeckReview's async first-card fetch: the reviewer is
        // "not active" (None) for the first couple polls, then the card lands.
        let calls = std::cell::Cell::new(0);
        let got = poll_current_card(
            || {
                let n = calls.get();
                calls.set(n + 1);
                Ok(if n < 2 { None } else { Some(dummy_card()) })
            },
            Duration::from_millis(200),
            Duration::from_millis(1),
        )
        .unwrap();
        assert!(got.is_some());
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn poll_gives_up_as_none_after_budget() {
        // A genuinely empty / limit-capped deck never yields a card; after the
        // budget the poll reports None so the caller can skip the deck.
        let calls = std::cell::Cell::new(0);
        let got = poll_current_card(
            || {
                calls.set(calls.get() + 1);
                Ok(None)
            },
            Duration::from_millis(5),
            Duration::from_millis(1),
        )
        .unwrap();
        assert!(got.is_none());
        assert!(
            calls.get() > 1,
            "should have retried, got {} calls",
            calls.get()
        );
    }

    #[test]
    fn poll_propagates_fetch_error() {
        let got = poll_current_card(
            || Err(Error::AnkiConnect("boom".into())),
            Duration::from_millis(50),
            Duration::from_millis(1),
        );
        assert!(matches!(got, Err(Error::AnkiConnect(m)) if m == "boom"));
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
                    "1": {"deck_id": 1, "name": "Spanish", "new_count": 1, "learn_count": 0, "review_count": 2},
                    "2": {"deck_id": 2, "name": "French", "new_count": 0, "learn_count": 1, "review_count": 0}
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
    fn deck_stats_uses_qualified_name_for_nested_decks() {
        // Regression: `getDeckStats` reports a nested deck's own short name
        // ("Verbs"), not its "Parent::Child" path. Using the short name to
        // call `guiDeckReview` silently fails (AnkiConnect can't resolve it),
        // which left the picker's "top-level only" filter as a no-op and
        // made every subdeck entry non-functional. `deck_stats` must recover
        // the qualified name via `deckNamesAndIds`, keyed by deck id.
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"deckNamesAndIds"}"#);
            then.status(200).json_body(json!({
                "result": {"Spanish": 1, "Spanish::Verbs": 2},
                "error": null
            }));
        });
        server.mock(|when, then| {
            when.method(POST)
                .json_body_includes(r#"{"action":"getDeckStats"}"#);
            then.status(200).json_body(json!({
                "result": {
                    "1": {"deck_id": 1, "name": "Spanish", "new_count": 5, "learn_count": 0, "review_count": 0},
                    "2": {"deck_id": 2, "name": "Verbs", "new_count": 2, "learn_count": 0, "review_count": 0}
                },
                "error": null
            }));
        });
        let client = HttpAnkiClient::new(server.url("/"));
        let mut stats = client.deck_stats().unwrap();
        stats.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(stats[0].name, "Spanish");
        assert_eq!(stats[1].name, "Spanish::Verbs");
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

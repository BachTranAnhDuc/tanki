use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FieldValue {
    pub value: String,
    #[serde(default)]
    pub order: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurrentCard {
    #[serde(rename = "cardId")]
    pub card_id: i64,
    pub question: String,
    pub answer: String,
    #[serde(rename = "deckName")]
    pub deck_name: String,
    #[serde(default)]
    pub buttons: Vec<u8>,
    #[serde(rename = "nextReviews", default)]
    pub next_reviews: Vec<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldValue>,
    #[serde(rename = "modelName", default)]
    pub model_name: String,
}

/// The subset of AnkiConnect's `cardsInfo` result tanki needs. `ord` is the
/// card's zero-based ordinal within its note; on a cloze card it identifies
/// which `{{cN::…}}` deletion this card tests (`N == ord + 1`), which
/// `guiCurrentCard` does not report.
#[derive(Debug, Clone, Deserialize)]
pub struct CardInfo {
    pub ord: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeckStat {
    pub deck_id: i64,
    pub name: String,
    pub new_count: u32,
    pub learn_count: u32,
    pub review_count: u32,
}

impl DeckStat {
    pub fn total(&self) -> u32 {
        self.new_count + self.learn_count + self.review_count
    }
}

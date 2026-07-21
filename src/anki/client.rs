use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

pub trait AnkiClient {
    fn version(&self) -> Result<u32>;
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
}

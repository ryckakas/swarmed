//! What a host answers a phone's request: the head of an answer.
//!
//! It comes on the request's own stream (`asking.rs`): the head, a frame as every message is, and
//! behind it the body as it is. A refusal's body is a [`Refused`](crate::Refused).
//!
//! **A body shorter than its length was cut off.** iroh finishes a stream that its writer dropped,
//! so to the phone a body that broke off ends as a whole one does. The length alone tells them
//! apart, so whoever reads a body counts it, and takes a short one for no answer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::first::Unreadable;
use crate::frame::{self, TooLong};

/// What a host answers, before the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerHead {
    /// How it went, by HTTP's numbers.
    pub status: u16,
    /// The headers the page is to have with the answer, by HTTP's names, such as the body's type
    /// and the policy a document is shown under. How the body crosses is not among them: `coding`
    /// and `length` say that.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// How the body is packed; none when it crosses as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coding: Option<Coding>,
    /// How many bytes of body follow the head as they cross, so of the packed body if it is packed.
    ///
    /// None for the events alone, whose lines follow until the stream ends (`events.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
}

/// How a body is packed.
///
/// Every phone unpacks these without saying so. A head that names another cannot be read, since its
/// body would be taken for what it is not. So a host packs in a new way only for a phone that said
/// it knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coding {
    /// As `gzip` does.
    Gzip,
}

impl AnswerHead {
    /// Reads a head's body.
    pub fn read(body: &[u8]) -> Result<Self, Unreadable> {
        serde_json::from_slice(body).map_err(|_| Unreadable)
    }

    /// The head as it goes onto the stream, before the answer's body.
    pub fn framed(&self) -> Result<Vec<u8>, TooLong> {
        frame::message(self, frame::ANSWER_HEAD)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::AnswerHead;
    use crate::first::Unreadable;
    use crate::frame;

    #[test]
    fn a_body_packed_in_a_way_nobody_knows_is_not_taken_for_a_plain_one() {
        for coding in [json!("br"), json!("GZIP"), json!(7), json!("")] {
            let head = json!({ "status": 200, "coding": coding, "length": 9 }).to_string();
            let read = AnswerHead::read(head.as_bytes());
            assert_eq!(read, Err(Unreadable), "{coding}");
        }
    }

    #[test]
    fn a_head_without_a_status_is_refused() {
        for head in [json!({ "length": 9 }), json!({ "status": "200" })] {
            let read = AnswerHead::read(head.to_string().as_bytes());
            assert_eq!(read, Err(Unreadable), "{head}");
        }
    }

    /// An MCP app's headers are the longest there are: its policy names up to 32 origins of each of
    /// three kinds (`apps.rs` in the core), and those its files come from in five places. Its list
    /// names each once more, in quotes, which JSON writes with a sign before them.
    #[test]
    fn the_longest_headers_of_an_mcp_app_fit_into_a_head() {
        let origin = format!("https://{}:65535", "a".repeat(253));
        let policy = format!("{origin} ").repeat(32 * (5 + 1 + 1));
        let list = format!("\"{origin}\" ").repeat(32 * 3);
        let head = |policy: String| AnswerHead {
            status: 200,
            headers: BTreeMap::from([
                ("Content-Security-Policy".into(), policy),
                ("Connection-Allowlist".into(), list.clone()),
            ]),
            coding: None,
            length: Some(4 * 1024 * 1024),
        };
        // With room for the few directives and headers beside them.
        assert!(head(policy + &"a".repeat(1024)).framed().is_ok());

        let too_long = head("a".repeat(frame::ANSWER_HEAD)).framed();
        assert_eq!(
            too_long.expect_err("over the limit").limit,
            frame::ANSWER_HEAD
        );
    }
}

//! The pictures of a message, which a page hands over before the message itself. A real host keeps
//! each as a file (`crates/core/src/pasted.rs`). Here they are only counted and measured, so that who
//! tries the app out can compare that with what the message box showed. **Nothing of what is in them
//! is said, and they are never on the disk.**

use serde_json::Value;

/// Where the page is told that they are: no folder of this computer, but one below that of
/// `made-up/attachments_root.json`.
const FOLDER: &str = "/sample/attachments";

/// How many bytes each picture has that the call `asked` brings in base64.
pub(crate) fn sizes(asked: &Value) -> Result<Vec<usize>, String> {
    let pictures = asked["images"].as_array().into_iter().flatten();
    let sizes = pictures.map(|picture| picture.as_str().and_then(size));
    let sizes: Option<_> = sizes.collect();
    sizes.ok_or_else(|| "A picture is not in base64.".to_owned())
}

/// How many bytes `base64` stands for, or none if it is something else.
fn size(base64: &str) -> Option<usize> {
    let letters = base64.trim_end_matches('=');
    let signs = base64.len() - letters.len();
    let is_one = |letter: u8| letter.is_ascii_alphanumeric() || b"+/".contains(&letter);
    let fits = base64.len().is_multiple_of(4) && signs <= 2 && letters.bytes().all(is_one);
    (fits && !letters.is_empty()).then(|| base64.len() / 4 * 3 - signs)
}

/// The line for who tries the app out: numbers, and nothing else.
pub(crate) fn said(sizes: &[usize]) -> String {
    let each: Vec<String> = sizes.iter().map(ToString::to_string).collect();
    format!(
        "Pictures of a message: {}. Bytes of each: {}. None is kept.",
        sizes.len(),
        each.join(", ")
    )
}

/// The path that the page is given for each of so `many` pictures for the session `id`.
pub(crate) fn paths(id: i64, many: usize) -> Vec<String> {
    let path = |number| format!("{FOLDER}/{id}/pasted-{number}.jpg");
    (1..=many).map(path).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{FOLDER, said, sizes};
    use crate::alike::made_up;

    #[test]
    fn each_picture_is_measured_as_it_was_before_base64() {
        let asked = json!({ "images": ["AAAA", "AAAAAA==", "AAAAAAA=", "+/+/"] });
        assert_eq!(sizes(&asked), Ok(vec![3, 4, 5, 3]));
        assert_eq!(sizes(&json!({})), Ok(vec![]));
    }

    #[test]
    fn what_is_not_in_base64_is_refused() {
        for wrong in [
            json!(""),
            json!("AAA"),
            json!("A==="),
            json!("===="),
            json!("AA A"),
            json!("data:image/jpeg;base64,AAAA"),
            json!(3),
        ] {
            let asked = json!({ "images": ["AAAA", wrong] });
            let refused = Err("A picture is not in base64.".to_owned());
            assert_eq!(sizes(&asked), refused, "{wrong}");
        }
    }

    #[test]
    fn only_numbers_are_said_of_them() {
        assert_eq!(
            said(&[312_406, 287_113]),
            "Pictures of a message: 2. Bytes of each: 312406, 287113. None is kept."
        );
    }

    #[test]
    fn they_are_said_to_be_where_the_page_looks_for_pictures() {
        let root = made_up().join("attachments_root.json");
        let root = std::fs::read_to_string(root).expect("the folder's name");
        assert_eq!(root.trim(), json!(FOLDER).to_string());
    }
}

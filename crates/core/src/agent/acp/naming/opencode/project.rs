//! OpenCode can import a directory's plugins even during config discovery. Read its project
//! documents as data and let the CLI resolve only the model in a private directory.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

pub(super) fn snapshot(root: &Path, needs_model: bool) -> io::Result<Option<TempDir>> {
    let root = root.canonicalize()?;
    let ancestors: Vec<_> = root.ancestors().collect();
    let mut model = None;
    // OpenCode reads all direct documents first, then .opencode directories, each
    // from the outermost parent inward. A jsonc file follows its json sibling.
    for directory in ancestors.iter().rev() {
        read_directory(directory, &mut model)?;
    }
    for directory in ancestors.iter().rev() {
        let dir = directory.join(".opencode");
        if existing(&dir)?.is_none() {
            continue;
        }
        if contains_plugins(&dir.join("plugin"))? || contains_plugins(&dir.join("plugins"))? {
            return Err(io::ErrorKind::Unsupported.into());
        }
        read_directory(&dir, &mut model)?;
    }
    model
        .filter(|_| needs_model)
        .map(model_directory)
        .transpose()
}

fn contains_plugins(path: &Path) -> io::Result<bool> {
    Ok(existing(path)?.is_some() && fs::read_dir(path)?.next().transpose()?.is_some())
}

fn existing(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(stat) if stat.is_symlink() => Err(io::ErrorKind::Unsupported.into()),
        Ok(stat) => Ok(Some(stat)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_directory(dir: &Path, model: &mut Option<Value>) -> io::Result<()> {
    for file in ["opencode.json", "opencode.jsonc"] {
        if let Some(doc) = read_document(&dir.join(file))? {
            apply(&doc, model)?;
        }
    }
    Ok(())
}

pub(super) fn read_document(path: &Path) -> io::Result<Option<Value>> {
    const LIMIT: u64 = 1024 * 1024;
    let Some(stat) = existing(path)? else {
        return Ok(None);
    };
    if !stat.is_file() || stat.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(serde_json::from_str(
        &crate::mcp_opencode::plain_json(&text),
    )?))
}

fn apply(doc: &Value, model: &mut Option<Value>) -> io::Result<()> {
    let doc = doc.as_object().ok_or(io::ErrorKind::InvalidData)?;
    // Provider definitions and executable plugins can select another account. Loading
    // them in the naming process would give repository code access to its credentials.
    if doc.iter().any(|(key, value)| {
        let empty = value.as_array().is_some_and(Vec::is_empty)
            || value.as_object().is_some_and(serde_json::Map::is_empty);
        key == "enabled_providers"
            || !empty
                && matches!(
                    key.as_str(),
                    "provider"
                        | "providers"
                        | "models"
                        | "integrations"
                        | "plugin"
                        | "plugins"
                        | "disabled_providers"
                        | "policies"
                        | "enterprise"
                )
    }) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    if let Some(value) = doc.get("model") {
        *model = Some(value.clone());
    }
    Ok(())
}

fn model_directory(model: Value) -> io::Result<TempDir> {
    // Only literal provider/model references travel across. In particular, never let the
    // native config parser expand a project-authored {file:...} or {env:...} expression.
    let reference = match model {
        Value::String(text) => super::Model::parse(&text).ok_or(io::ErrorKind::InvalidData)?,
        object => serde_json::from_value(object)?,
    };
    let mut id = format!("{}/{}", reference.provider, reference.id);
    if let Some(variant) = &reference.variant {
        id.push('#');
        id.push_str(variant);
    }
    if id.contains(['{', '}']) || super::Model::parse(&id).as_ref() != Some(&reference) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let directory = tempfile::tempdir()?;
    fs::write(
        directory.path().join("opencode.json"),
        json!({"model":id}).to_string(),
    )?;
    Ok(directory)
}

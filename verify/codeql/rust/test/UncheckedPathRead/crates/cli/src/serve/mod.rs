use std::collections::BTreeMap;
use std::path::Path;

use super::claims::on_disk;
use super::query::readable;

pub enum Value {
    Object(BTreeMap<String, Value>),
    String(String),
}

pub struct SourceKey {
    pub file: String,
}

/// Stands for serde_json::from_value, which the query knows by its name.
fn from_value(_value: Value) -> Result<SourceKey, String> {
    Err("the library is not part of the test".to_string())
}

/// The arguments of a call as the filter of a question, as the server makes it.
fn filter(arguments: BTreeMap<String, Value>) -> Result<SourceKey, String> {
    from_value(Value::Object(arguments)).map_err(|error| format!("not valid: {error}"))
}

/// Checked: no alert.
pub fn get_source(root: &Path, arguments: BTreeMap<String, Value>) -> Result<Vec<u8>, String> {
    let key = filter(arguments)?;
    let path = readable(root, &key.file)?;
    std::fs::read(path).map_err(|error| error.to_string())
}

/// Looked up with its own check: no alert.
pub fn mentioned(root: &Path, arguments: BTreeMap<String, Value>) -> Result<bool, String> {
    let key = filter(arguments)?;
    Ok(on_disk(root, &key.file))
}

/// Not checked: an alert.
pub fn get_source_unchecked(
    root: &Path,
    arguments: BTreeMap<String, Value>,
) -> Result<Vec<u8>, String> {
    let key = filter(arguments)?;
    std::fs::read(root.join(&key.file)).map_err(|error| error.to_string())
}

/// Not checked, the path made as readable makes it: an alert.
pub fn get_source_joined(
    root: &Path,
    arguments: BTreeMap<String, Value>,
) -> Result<Vec<u8>, String> {
    let key = filter(arguments)?;
    let file = key.file.trim_start_matches("./").to_string();
    let mut path = root.to_path_buf();
    for part in Path::new(&file).components() {
        path.push(part);
    }
    std::fs::read(&path).map_err(|error| error.to_string())
}

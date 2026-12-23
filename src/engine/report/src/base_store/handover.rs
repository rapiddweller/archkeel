use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::explorer::ExplorerPart;
use crate::location::Location;

/// Temporary: the map view of typed records while the builders move to the typed records.
pub(crate) fn explorer_values<'a>(
    parts: impl Iterator<Item = (Option<&'a str>, &'a ExplorerPart)>,
) -> Result<Value, String> {
    parts
        .map(|(scope, part)| {
            let mut value = serde_json::to_value(part).map_err(|error| error.to_string())?;
            if let (Some(scope), Some(row)) = (scope, value.as_object_mut()) {
                row.insert("part".to_owned(), Value::String(scope.to_owned()));
            }
            Ok(value)
        })
        .collect::<Result<_, _>>()
        .map(Value::Array)
}

/// One location as the record rows publish it.
pub(crate) fn location_value(id: &str, place: &Location) -> Value {
    let mut row = serde_json::json!(place);
    row["evidence_id"] = Value::String(id.to_owned());
    row
}

/// Temporary: the map view of the recorded locations.
pub(crate) fn location_values(locations: &BTreeMap<String, Location>) -> Map<String, Value> {
    locations
        .iter()
        .map(|(id, place)| (id.clone(), location_value(id, place)))
        .collect()
}

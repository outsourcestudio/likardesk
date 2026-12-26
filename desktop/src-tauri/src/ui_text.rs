//! Text the interface shows. The core sends a key of `ui/i18n.js` and the values for it, never a
//! finished sentence: the interface knows the language, the core does not.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UiText {
    pub key: &'static str,
    pub args: BTreeMap<&'static str, String>,
}

impl UiText {
    pub fn new(key: &'static str) -> Self {
        Self { key, args: BTreeMap::new() }
    }

    pub fn arg(mut self, name: &'static str, value: impl ToString) -> Self {
        self.args.insert(name, value.to_string());
        self
    }
}

/// Commands report errors as strings, so a translatable one travels as JSON.
impl From<UiText> for String {
    fn from(text: UiText) -> Self {
        serde_json::to_string(&text).unwrap_or_else(|_| text.key.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_travels_as_json() {
        let failed = || -> Result<(), String> {
            Err(UiText::new("err_scan").arg("chars", 12).arg("pages", 3))?;
            Ok(())
        };
        assert_eq!(failed().unwrap_err(), r#"{"key":"err_scan","args":{"chars":"12","pages":"3"}}"#);
    }
}

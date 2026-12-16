use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Scroll {
    values: BTreeMap<String, i64>,
}

impl Scroll {
    pub(crate) fn parse(description: &str) -> Self {
        let values = description
            .split_whitespace()
            .filter_map(|pair| pair.split_once('='))
            .filter_map(|(key, value)| Some((key.to_owned(), value.parse().ok()?)))
            .collect();
        Self { values }
    }

    pub fn value(&self, key: &str) -> Option<i64> {
        self.values.get(key).copied()
    }

    pub fn is(&self, key: &str) -> bool {
        self.value(key) == Some(1)
    }
}

impl fmt::Debug for Scroll {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pairs: Vec<String> = self
            .values
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        f.write_str(&pairs.join(" "))
    }
}

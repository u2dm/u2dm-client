use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Catalog {
    pub scenarios: Vec<CatalogEntry>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CatalogEntry {
    pub env: String,
    pub summary: String,
    pub combinable: bool,
    pub current: Option<String>,
    pub notes: Vec<String>,
    pub values: Vec<CatalogValue>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CatalogValue {
    pub value: String,
    pub effect: String,
    pub note: String,
}

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryRecord {
    pub id: String,
    pub name: String,
    pub site: String,
    pub lang: String,
    pub version: String,
    pub url: String,
    #[serde(default)] pub icon_url: Option<String>,
    #[serde(default)] pub anchors: Vec<String>,
    #[serde(default)] pub tags: Vec<String>,
    #[serde(default)] pub crosswalk_url: Option<String>,
    #[serde(default)] pub mapping_url: Option<String>,
}

pub fn is_lnreader_compatible(record: &RegistryRecord) -> bool {
    !record.id.is_empty()
        && !record.name.is_empty()
        && record.site.starts_with("http")
        && record.url.starts_with("http")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_lnreader_shape_with_extensions() {
        let record = RegistryRecord {
            id: "ao3".into(), name: "Archive of Our Own".into(), site: "https://archiveofourown.org".into(),
            lang: "English".into(), version: "1.0.0".into(), url: "https://example.com/ao3.js".into(),
            icon_url: None, anchors: vec!["romance".into()], tags: vec!["fanfiction".into()],
            crosswalk_url: None, mapping_url: None,
        };
        assert!(is_lnreader_compatible(&record));
    }
}

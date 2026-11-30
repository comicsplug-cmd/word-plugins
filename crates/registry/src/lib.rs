use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRecord {
    pub id: String,
    pub name: String,
    pub site: String,
    pub lang: String,
    pub version: String,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub crosswalk_url: Option<String>,
    #[serde(default)]
    pub mapping_url: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RecordError {
    #[error("source id is empty or invalid")]
    InvalidId,
    #[error("source name is empty")]
    EmptyName,
    #[error("source site must use HTTPS")]
    InvalidSite,
    #[error("source language is empty")]
    EmptyLanguage,
    #[error("source version is empty")]
    EmptyVersion,
}

pub fn validate(record: &SourceRecord) -> Result<(), RecordError> {
    if record.id.is_empty()
        || !record
            .id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(RecordError::InvalidId);
    }
    if record.name.trim().is_empty() {
        return Err(RecordError::EmptyName);
    }
    if !record.site.starts_with("https://") {
        return Err(RecordError::InvalidSite);
    }
    if record.lang.trim().is_empty() {
        return Err(RecordError::EmptyLanguage);
    }
    if record.version.trim().is_empty() {
        return Err(RecordError::EmptyVersion);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> SourceRecord {
        SourceRecord {
            id: "ao3".into(),
            name: "Archive of Our Own".into(),
            site: "https://archiveofourown.org".into(),
            lang: "English".into(),
            version: "0.1.0".into(),
            anchors: vec!["romance".into()],
            tags: vec!["fanfiction".into()],
            crosswalk_url: None,
            mapping_url: None,
        }
    }

    #[test]
    fn validates_native_source_metadata() {
        assert_eq!(validate(&record()), Ok(()));
    }

    #[test]
    fn rejects_non_https_sites() {
        let mut source = record();
        source.site = "http://archiveofourown.org".into();
        assert_eq!(validate(&source), Err(RecordError::InvalidSite));
    }
}

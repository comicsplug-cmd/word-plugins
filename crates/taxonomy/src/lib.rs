use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Taxonomy {
    pub version: u32,
    pub anchors: Vec<TaxonomyItem>,
    pub tags: Vec<TaxonomyItem>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonomyItem {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub synonyms: Vec<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub route: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crosswalk {
    pub plugin_id: String,
    #[serde(default, rename = "match")]
    pub match_: MatchOptions,
    pub rules: Vec<CrosswalkRule>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchOptions {
    #[serde(default = "default_true")]
    pub case_insensitive: bool,
    #[serde(default = "default_true")]
    pub trim: bool,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            case_insensitive: true,
            trim: true,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrosswalkRule {
    pub raw: serde_json::Value,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Mapped {
    pub anchors: Vec<String>,
    pub tags: Vec<String>,
    pub kind: String,
}

fn normalize(value: &str, options: &MatchOptions) -> String {
    let mut value = if options.trim {
        value.trim().to_string()
    } else {
        value.to_string()
    };
    if options.case_insensitive {
        value = value.to_lowercase();
    }
    value
}

fn raw_values(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::String(value) => vec![value.clone()],
        serde_json::Value::Array(values) => values
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn map_raw(
    raw: &[&str],
    taxonomy: &Taxonomy,
    crosswalk: &Crosswalk,
) -> Result<Mapped, String> {
    validate_crosswalk(taxonomy, crosswalk)?;
    let mut anchors = HashSet::new();
    let mut tags = HashSet::new();

    for input in raw {
        let input = normalize(input, &crosswalk.match_);
        let mut matched = false;

        for rule in &crosswalk.rules {
            if rule.raw.as_str() == Some("*") {
                continue;
            }
            let rule_matches = raw_values(&rule.raw)
                .iter()
                .any(|candidate| normalize(candidate, &crosswalk.match_) == input);
            if rule_matches {
                anchors.extend(rule.anchors.iter().cloned());
                tags.extend(rule.tags.iter().cloned());
                matched = true;
                break;
            }
        }

        let fallback = crosswalk
            .rules
            .iter()
            .find(|rule| rule.raw.as_str() == Some("*"));
        if let (false, Some(fallback)) = (matched, fallback) {
            anchors.extend(fallback.anchors.iter().cloned());
            tags.extend(fallback.tags.iter().cloned());
        }
    }

    let mut anchors: Vec<_> = anchors.into_iter().collect();
    let mut tags: Vec<_> = tags.into_iter().collect();
    anchors.sort();
    tags.sort();

    let kind = tags
        .iter()
        .find_map(|tag_id| {
            taxonomy
                .tags
                .iter()
                .find(|tag| &tag.id == tag_id)
                .and_then(|tag| tag.route.clone())
        })
        .unwrap_or_else(|| "novel".to_string());

    Ok(Mapped {
        anchors,
        tags,
        kind,
    })
}

pub fn validate_crosswalk(taxonomy: &Taxonomy, crosswalk: &Crosswalk) -> Result<(), String> {
    let anchors: HashMap<_, _> = taxonomy
        .anchors
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let tags: HashMap<_, _> = taxonomy
        .tags
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();

    for rule in &crosswalk.rules {
        for anchor in &rule.anchors {
            if !anchors.contains_key(anchor.as_str()) {
                return Err(format!(
                    "unknown anchor '{}' in plugin '{}'",
                    anchor, crosswalk.plugin_id
                ));
            }
        }
        for tag in &rule.tags {
            if !tags.contains_key(tag.as_str()) {
                return Err(format!(
                    "unknown tag '{}' in plugin '{}'",
                    tag, crosswalk.plugin_id
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taxonomy() -> Taxonomy {
        serde_json::from_str(include_str!("../../../taxonomy/master.json")).unwrap()
    }

    fn crosswalk() -> Crosswalk {
        serde_json::from_str(
            r#"{"pluginId":"test","match":{"caseInsensitive":true,"trim":true},"rules":[{"raw":"Fanfiction","tags":["fanfiction"]},{"raw":"Sci-Fi","anchors":["scifi"]},{"raw":"*","tags":["unsorted"]}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn routes_fanfiction_by_mapped_tag() {
        let mapped = map_raw(&["Fanfiction", "Sci-Fi"], &taxonomy(), &crosswalk()).unwrap();
        assert_eq!(mapped.kind, "fanfic");
        assert_eq!(mapped.anchors, vec!["scifi"]);
        assert_eq!(mapped.tags, vec!["fanfiction"]);
    }

    #[test]
    fn applies_wildcard_only_when_no_rule_matches() {
        let mapped = map_raw(&["Unknown"], &taxonomy(), &crosswalk()).unwrap();
        assert_eq!(mapped.kind, "novel");
        assert_eq!(mapped.tags, vec!["unsorted"]);
    }

    #[test]
    fn normalizes_case_and_whitespace() {
        let mapped = map_raw(&["  sci-fi  "], &taxonomy(), &crosswalk()).unwrap();
        assert_eq!(mapped.anchors, vec!["scifi"]);
    }

    #[test]
    fn rejects_unknown_taxonomy_ids() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"broken","rules":[{"raw":"X","anchors":["not-a-genre"]}]}"#,
        )
        .unwrap();
        assert!(validate_crosswalk(&taxonomy, &crosswalk).is_err());
    }

    #[test]
    fn ao3_crosswalk_routes_explicit_fanfiction_metadata() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(include_str!(
            "../../../plugins/english/ao3/crosswalk.json"
        ))
        .unwrap();
        let mapped = map_raw(
            &["Fanfiction", "Romance", "Unmapped AO3 tag"],
            &taxonomy,
            &crosswalk,
        )
        .unwrap();
        assert_eq!(mapped.kind, "fanfic");
        assert_eq!(mapped.anchors, vec!["romance"]);
        assert!(mapped.tags.iter().any(|tag| tag == "fanfiction"));
        assert!(mapped.tags.iter().any(|tag| tag == "unsorted"));
    }
}

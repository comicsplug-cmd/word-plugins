use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// The taxonomy is versioned data. A source never ships taxonomy IDs in its bundle;
/// it reports the raw labels and the app maps them through a crosswalk.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taxonomy {
    pub version: u32,
    pub anchors: Vec<TaxonomyItem>,
    pub tags: Vec<TaxonomyItem>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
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

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crosswalk {
    pub plugin_id: String,
    #[serde(default, rename = "match")]
    pub match_: MatchOptions,
    pub rules: Vec<CrosswalkRule>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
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

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrosswalkRule {
    /// A single label or a list of equivalent labels, for example
    /// `"Cultivation"` or `["Xianxia", "Xuanhuan"]`.
    pub raw: serde_json::Value,
    /// Exactly one anchor may be produced by a rule.
    #[serde(default)]
    pub anchor: Option<String>,
    /// Legacy form. Accepted while old crosswalks are migrated, but never more
    /// than one entry is allowed.
    #[serde(default)]
    pub anchors: Vec<String>,
    /// Higher weight wins when a work carries several genres. Default 0 keeps
    /// the source's own label order as the tie-breaker.
    #[serde(default)]
    pub weight: i32,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// The app-facing classification result. `anchor` is always exactly one ID;
/// `tags` are details; `space` is `novel` or `fanfiction`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Mapped {
    pub anchor: String,
    pub tags: Vec<String>,
    pub space: String,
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
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn raw_values(value: &serde_json::Value) -> Result<Vec<String>, String> {
    match value {
        serde_json::Value::String(value) => Ok(vec![value.clone()]),
        serde_json::Value::Array(values) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "crosswalk raw arrays must contain strings".to_string())
            })
            .collect(),
        _ => Err("crosswalk raw must be a string or an array of strings".to_string()),
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn item_names(item: &TaxonomyItem) -> impl Iterator<Item = &str> {
    std::iter::once(item.label.as_str()).chain(item.synonyms.iter().map(String::as_str))
}

fn validate_item(item: &TaxonomyItem, kind: &str) -> Result<(), String> {
    if !valid_id(&item.id) {
        return Err(format!("invalid {kind} id '{}'", item.id));
    }
    if item.label.trim().is_empty() {
        return Err(format!("{kind} '{}' has an empty label", item.id));
    }
    Ok(())
}

/// Validate the canonical taxonomy itself. Duplicate labels or synonyms inside
/// one namespace are rejected so mapping is deterministic.
pub fn validate_taxonomy(taxonomy: &Taxonomy) -> Result<(), String> {
    if taxonomy.version == 0 {
        return Err("taxonomy version must be positive".to_string());
    }

    let mut anchor_ids = HashSet::new();
    let mut anchor_names: HashMap<String, String> = HashMap::new();
    for item in &taxonomy.anchors {
        validate_item(item, "anchor")?;
        if !anchor_ids.insert(item.id.clone()) {
            return Err(format!("duplicate anchor id '{}'", item.id));
        }
        for name in item_names(item) {
            let key = normalize(name, &MatchOptions::default());
            if key.is_empty() {
                return Err(format!("anchor '{}' has an empty synonym", item.id));
            }
            if let Some(existing) = anchor_names.insert(key.clone(), item.id.clone()) {
                return Err(format!(
                    "anchor label/synonym '{key}' is shared by '{existing}' and '{}'",
                    item.id
                ));
            }
        }
    }

    let mut tag_ids = HashSet::new();
    let mut tag_names: HashMap<String, String> = HashMap::new();
    for item in &taxonomy.tags {
        validate_item(item, "tag")?;
        if !tag_ids.insert(item.id.clone()) {
            return Err(format!("duplicate tag id '{}'", item.id));
        }
        for name in item_names(item) {
            let key = normalize(name, &MatchOptions::default());
            if key.is_empty() {
                return Err(format!("tag '{}' has an empty synonym", item.id));
            }
            if let Some(existing) = tag_names.insert(key.clone(), item.id.clone()) {
                return Err(format!(
                    "tag label/synonym '{key}' is shared by '{existing}' and '{}'",
                    item.id
                ));
            }
        }
        if let Some(route) = &item.route {
            if route != "fanfic" {
                return Err(format!(
                    "tag '{}' has unsupported route '{}'; the only route is 'fanfic'",
                    item.id, route
                ));
            }
        }
    }

    if !anchor_ids.contains("general") {
        return Err("taxonomy must define a 'general' anchor as the final fallback".to_string());
    }
    let fanfiction = taxonomy
        .tags
        .iter()
        .find(|item| item.id == "fanfiction")
        .ok_or_else(|| "taxonomy must define a 'fanfiction' tag".to_string())?;
    if fanfiction.route.as_deref() != Some("fanfic") {
        return Err("the 'fanfiction' tag must use route 'fanfic'".to_string());
    }
    Ok(())
}

fn effective_anchor(rule: &CrosswalkRule) -> Option<&str> {
    rule.anchor
        .as_deref()
        .or_else(|| rule.anchors.first().map(String::as_str))
}

/// Validate a source crosswalk against the canonical taxonomy.
pub fn validate_crosswalk(taxonomy: &Taxonomy, crosswalk: &Crosswalk) -> Result<(), String> {
    validate_taxonomy(taxonomy)?;
    if !valid_id(&crosswalk.plugin_id) {
        return Err(format!("invalid plugin id '{}'", crosswalk.plugin_id));
    }
    if crosswalk.rules.is_empty() {
        return Err("crosswalk has no rules".to_string());
    }

    let anchors: HashSet<&str> = taxonomy
        .anchors
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    let tags: HashSet<&str> = taxonomy.tags.iter().map(|item| item.id.as_str()).collect();
    let mut seen_raw = HashSet::new();
    let mut wildcards = 0usize;

    for rule in &crosswalk.rules {
        let raws = raw_values(&rule.raw)?;
        if raws.is_empty() {
            return Err("crosswalk rule has an empty raw value".to_string());
        }
        let anchor_count = usize::from(rule.anchor.is_some()) + rule.anchors.len();
        if anchor_count > 1 {
            return Err("crosswalk rule may map to at most one anchor".to_string());
        }
        if let Some(anchor) = effective_anchor(rule) {
            if !anchors.contains(anchor) {
                return Err(format!(
                    "unknown anchor '{}' in plugin '{}'",
                    anchor, crosswalk.plugin_id
                ));
            }
        }
        for tag in &rule.tags {
            if !tags.contains(tag.as_str()) {
                return Err(format!(
                    "unknown tag '{}' in plugin '{}'",
                    tag, crosswalk.plugin_id
                ));
            }
        }
        if effective_anchor(rule).is_none() && rule.tags.is_empty() {
            return Err("crosswalk rule must produce an anchor or at least one tag".to_string());
        }
        if rule.weight < -1000 || rule.weight > 1000 {
            return Err(format!(
                "crosswalk weight {} is outside -1000..=1000",
                rule.weight
            ));
        }

        let has_wildcard = raws.iter().any(|raw| raw.trim() == "*");
        if has_wildcard {
            if raws.len() != 1 {
                return Err("a wildcard must be the only raw value in its rule".to_string());
            }
            wildcards += 1;
            if wildcards > 1 {
                return Err("crosswalk may contain at most one wildcard rule".to_string());
            }
        }

        for raw in raws {
            if raw.trim() == "*" {
                continue;
            }
            let key = normalize(&raw, &crosswalk.match_);
            if key.is_empty() {
                return Err("crosswalk rule has an empty raw label".to_string());
            }
            if !seen_raw.insert(key.clone()) {
                return Err(format!("duplicate raw label '{key}' in crosswalk"));
            }
        }
    }
    Ok(())
}

struct SynonymIndex<'a> {
    anchors: HashMap<String, &'a str>,
    tags: HashMap<String, &'a str>,
}

impl<'a> SynonymIndex<'a> {
    fn new(taxonomy: &'a Taxonomy, options: &MatchOptions) -> Self {
        let mut anchors = HashMap::new();
        for item in &taxonomy.anchors {
            for name in item_names(item) {
                anchors.insert(normalize(name, options), item.id.as_str());
            }
        }
        let mut tags = HashMap::new();
        for item in &taxonomy.tags {
            for name in item_names(item) {
                tags.insert(normalize(name, options), item.id.as_str());
            }
        }
        Self { anchors, tags }
    }
}

#[derive(Debug)]
struct Candidate<'a> {
    anchor: &'a str,
    weight: i32,
    input_index: usize,
}

/// Map raw source labels into exactly one anchor plus detail tags.
///
/// Resolution order per label:
/// 1. an explicit crosswalk rule,
/// 2. a taxonomy label or synonym,
/// 3. the crosswalk wildcard (usually the `unsorted` tag).
///
/// The anchor is selected by highest rule weight, then by the source's own
/// label order, then by taxonomy order. `general` is the final fallback.
pub fn map_raw(
    raw: &[String],
    taxonomy: &Taxonomy,
    crosswalk: &Crosswalk,
) -> Result<Mapped, String> {
    validate_crosswalk(taxonomy, crosswalk)?;
    let synonyms = SynonymIndex::new(taxonomy, &crosswalk.match_);
    let anchor_order: HashMap<&str, usize> = taxonomy
        .anchors
        .iter()
        .enumerate()
        .map(|(index, item)| (item.id.as_str(), index))
        .collect();
    let tag_route: HashMap<&str, &str> = taxonomy
        .tags
        .iter()
        .filter_map(|item| item.route.as_deref().map(|route| (item.id.as_str(), route)))
        .collect();

    let wildcard = crosswalk
        .rules
        .iter()
        .find(|rule| rule.raw.as_str() == Some("*"));

    let mut candidates: Vec<Candidate<'_>> = Vec::new();
    let mut tags: HashSet<&str> = HashSet::new();

    for (input_index, input) in raw.iter().enumerate() {
        let key = normalize(input, &crosswalk.match_);
        if key.is_empty() {
            continue;
        }

        let rule = crosswalk.rules.iter().find(|rule| {
            if rule.raw.as_str() == Some("*") {
                return false;
            }
            raw_values(&rule.raw)
                .map(|values| {
                    values
                        .iter()
                        .any(|candidate| normalize(candidate, &crosswalk.match_) == key)
                })
                .unwrap_or(false)
        });

        if let Some(rule) = rule {
            if let Some(anchor) = effective_anchor(rule) {
                candidates.push(Candidate {
                    anchor,
                    weight: rule.weight,
                    input_index,
                });
            }
            tags.extend(rule.tags.iter().map(String::as_str));
            continue;
        }

        let mut matched = false;
        if let Some(anchor) = synonyms.anchors.get(&key) {
            candidates.push(Candidate {
                anchor,
                weight: 0,
                input_index,
            });
            matched = true;
        }
        if let Some(tag) = synonyms.tags.get(&key) {
            tags.insert(tag);
            matched = true;
        }
        if matched {
            continue;
        }

        if let Some(rule) = wildcard {
            if let Some(anchor) = effective_anchor(rule) {
                candidates.push(Candidate {
                    anchor,
                    weight: -1000,
                    input_index,
                });
            }
            tags.extend(rule.tags.iter().map(String::as_str));
        }
    }

    let anchor = candidates
        .into_iter()
        .min_by(|left, right| {
            right
                .weight
                .cmp(&left.weight)
                .then_with(|| left.input_index.cmp(&right.input_index))
                .then_with(|| {
                    anchor_order
                        .get(left.anchor)
                        .unwrap_or(&usize::MAX)
                        .cmp(anchor_order.get(right.anchor).unwrap_or(&usize::MAX))
                })
                .then_with(|| left.anchor.cmp(right.anchor))
        })
        .map(|candidate| candidate.anchor.to_string())
        .unwrap_or_else(|| "general".to_string());

    let mut tags: Vec<String> = tags.into_iter().map(str::to_string).collect();
    tags.sort();

    let mut space: Option<&str> = None;
    for tag in &tags {
        if let Some(route) = tag_route.get(tag.as_str()) {
            match space {
                Some(existing) if existing != *route => {
                    return Err(format!(
                        "tags route to conflicting spaces: '{}' and '{}'",
                        existing, route
                    ))
                }
                Some(_) => {}
                None => space = Some(route),
            }
        }
    }

    Ok(Mapped {
        anchor,
        tags,
        space: match space {
            Some("fanfic") => "fanfiction".to_string(),
            Some(other) => other.to_string(),
            None => "novel".to_string(),
        },
    })
}

/// Split a comma-separated source genre string into labels.
pub fn split_labels(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taxonomy() -> Taxonomy {
        serde_json::from_str(include_str!("../../../taxonomy/master.json")).unwrap()
    }

    fn crosswalk() -> Crosswalk {
        serde_json::from_str(
            r#"{"pluginId":"test","match":{"caseInsensitive":true,"trim":true},"rules":[{"raw":"Fanfiction","tags":["fanfiction"]},{"raw":["Sci-Fi","Science Fiction"],"anchor":"scifi","weight":60},{"raw":"*","tags":["unsorted"]}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn routes_fanfiction_by_mapped_tag() {
        let mapped = map_raw(
            &["Fanfiction".to_string(), "Sci-Fi".to_string()],
            &taxonomy(),
            &crosswalk(),
        )
        .unwrap();
        assert_eq!(mapped.space, "fanfiction");
        assert_eq!(mapped.anchor, "scifi");
        assert_eq!(mapped.tags, vec!["fanfiction"]);
    }

    #[test]
    fn always_returns_exactly_one_anchor() {
        let mapped = map_raw(&["Unknown".to_string()], &taxonomy(), &crosswalk()).unwrap();
        assert_eq!(mapped.anchor, "general");
        assert_eq!(mapped.tags, vec!["unsorted"]);
    }

    #[test]
    fn higher_weight_wins_over_source_order() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"test","rules":[{"raw":"Fantasy","anchor":"fantasy","weight":10},{"raw":"Xianxia","anchor":"xianxia","weight":100}]}"#,
        )
        .unwrap();
        let mapped = map_raw(
            &["Fantasy".to_string(), "Xianxia".to_string()],
            &taxonomy,
            &crosswalk,
        )
        .unwrap();
        assert_eq!(mapped.anchor, "xianxia");
    }

    #[test]
    fn source_order_breaks_equal_weights() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"test","rules":[{"raw":"Fantasy","anchor":"fantasy"},{"raw":"Romance","anchor":"romance"}]}"#,
        )
        .unwrap();
        let mapped = map_raw(
            &["Romance".to_string(), "Fantasy".to_string()],
            &taxonomy,
            &crosswalk,
        )
        .unwrap();
        assert_eq!(mapped.anchor, "romance");
    }

    #[test]
    fn taxonomy_synonyms_are_a_fallback() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"test","rules":[{"raw":"*","tags":["unsorted"]}]}"#,
        )
        .unwrap();
        let mapped = map_raw(&["Cultivation".to_string()], &taxonomy, &crosswalk).unwrap();
        assert_eq!(mapped.anchor, "xianxia");
    }

    #[test]
    fn normalizes_case_and_whitespace() {
        let mapped = map_raw(&["  sci-fi  ".to_string()], &taxonomy(), &crosswalk()).unwrap();
        assert_eq!(mapped.anchor, "scifi");
    }

    #[test]
    fn rejects_unknown_taxonomy_ids() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"broken","rules":[{"raw":"X","anchor":"not-a-genre"}]}"#,
        )
        .unwrap();
        assert!(validate_crosswalk(&taxonomy, &crosswalk).is_err());
    }

    #[test]
    fn rejects_multiple_anchors_in_one_rule() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"broken","rules":[{"raw":"X","anchors":["action","fantasy"]}]}"#,
        )
        .unwrap();
        assert!(validate_crosswalk(&taxonomy, &crosswalk).is_err());
    }

    #[test]
    fn rejects_duplicate_raw_labels() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(
            r#"{"pluginId":"broken","rules":[{"raw":"X","anchor":"action"},{"raw":"x","anchor":"fantasy"}]}"#,
        )
        .unwrap();
        assert!(validate_crosswalk(&taxonomy, &crosswalk).is_err());
    }

    #[test]
    fn ao3_crosswalk_routes_explicit_fanfiction_metadata() {
        let taxonomy = taxonomy();
        let crosswalk: Crosswalk = serde_json::from_str(include_str!(
            "../../../plugins/english/archiveofourown/crosswalk.json"
        ))
        .unwrap();
        let mapped = map_raw(
            &[
                "Fanfiction".to_string(),
                "Romance".to_string(),
                "Unmapped AO3 tag".to_string(),
            ],
            &taxonomy,
            &crosswalk,
        )
        .unwrap();
        assert_eq!(mapped.space, "fanfiction");
        assert_eq!(mapped.anchor, "romance");
        assert!(mapped.tags.iter().any(|tag| tag == "fanfiction"));
        assert!(mapped.tags.iter().any(|tag| tag == "unsorted"));
    }
}

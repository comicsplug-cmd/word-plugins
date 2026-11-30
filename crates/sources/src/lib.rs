use std::collections::{btree_map::Entry, BTreeMap};
use std::sync::Arc;

use thiserror::Error;
use word_plugin_api::SourcePlugin;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("source id cannot be empty")]
    EmptySourceId,
    #[error("source id '{0}' is already registered")]
    DuplicateSource(String),
}

#[derive(Default)]
pub struct SourceRegistry {
    sources: BTreeMap<&'static str, Arc<dyn SourcePlugin>>,
}

impl SourceRegistry {
    pub fn register<P>(&mut self, source: P) -> Result<(), RegistryError>
    where
        P: SourcePlugin + 'static,
    {
        let id = source.id();
        if id.trim().is_empty() {
            return Err(RegistryError::EmptySourceId);
        }
        match self.sources.entry(id) {
            Entry::Vacant(entry) => {
                entry.insert(Arc::new(source));
                Ok(())
            }
            Entry::Occupied(entry) => Err(RegistryError::DuplicateSource(entry.key().to_string())),
        }
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn SourcePlugin>> {
        self.sources.get(id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn SourcePlugin>> {
        self.sources.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use word_plugin_api::{
        ChapterText, RawChapter, RawMetadata, SearchResult, SourceContext, SourceError,
    };

    struct TestSource(&'static str);

    #[async_trait]
    impl SourcePlugin for TestSource {
        fn id(&self) -> &'static str {
            self.0
        }

        fn name(&self) -> &'static str {
            "Test"
        }

        fn site(&self) -> &'static str {
            "https://example.invalid"
        }

        async fn search(
            &self,
            _context: &SourceContext,
            _query: &str,
            _page: u32,
        ) -> Result<Vec<SearchResult>, SourceError> {
            Ok(Vec::new())
        }

        async fn metadata(
            &self,
            _context: &SourceContext,
            _path: &str,
        ) -> Result<RawMetadata, SourceError> {
            Err(SourceError::NotFound)
        }

        async fn chapters(
            &self,
            _context: &SourceContext,
            _path: &str,
        ) -> Result<Vec<RawChapter>, SourceError> {
            Ok(Vec::new())
        }

        async fn chapter(
            &self,
            _context: &SourceContext,
            _path: &str,
        ) -> Result<ChapterText, SourceError> {
            Err(SourceError::NotFound)
        }
    }

    #[test]
    fn rejects_empty_and_duplicate_ids_and_returns_sorted_sources() {
        let mut registry = SourceRegistry::default();
        assert_eq!(
            registry.register(TestSource(" ")),
            Err(RegistryError::EmptySourceId)
        );
        registry.register(TestSource("z-source")).unwrap();
        registry.register(TestSource("a-source")).unwrap();
        assert_eq!(
            registry.register(TestSource("z-source")),
            Err(RegistryError::DuplicateSource("z-source".into()))
        );
        let sources = registry.all();
        let ids: Vec<_> = sources.iter().map(|source| source.id()).collect();
        assert_eq!(ids, vec!["a-source", "z-source"]);
    }
}

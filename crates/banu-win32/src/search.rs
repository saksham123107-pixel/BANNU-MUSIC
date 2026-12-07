//! Instant search for the native app: the same inverted index idea as the
//! engine, kept in-process so a keystroke never waits on a network or disk.

use banu_core::Catalog;

pub struct Index<'a> {
    catalog: &'a Catalog,
}

impl<'a> Index<'a> {
    pub fn new(catalog: &'a Catalog) -> Self {
        Index { catalog }
    }

    /// Ranked track ids for a query. Empty query returns nothing (the UI then
    /// shows the home shelves instead).
    pub fn query(&self, q: &str, limit: usize) -> Vec<String> {
        self.catalog
            .search_tracks(q, limit)
            .into_iter()
            .map(|t| t.id.clone())
            .collect()
    }
}

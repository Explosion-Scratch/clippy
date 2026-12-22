use crate::data::store::{HistoryItem, ItemPreview};
use std::time::{Duration, Instant};

pub struct AppState {
    pub items: Vec<HistoryItem>,
    pub selected: usize,
    pub filter: String,
    pub status: Option<String>,
    pub preview: Option<PreviewState>,
    pub has_more: bool,
    /// When the search changed; `None` once the items match it.
    changed_at: Option<Instant>,
    is_first_load: bool,
}

pub struct PreviewState {
    pub hash: String,
    pub content: ItemPreview,
}

impl AppState {
    pub fn new(filter: String) -> Self {
        AppState {
            items: Vec::new(),
            selected: 0,
            filter,
            status: None,
            preview: None,
            has_more: false,
            changed_at: Some(Instant::now()),
            is_first_load: true,
        }
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.changed_at = Some(Instant::now());
    }

    pub fn is_reload_pending(&self) -> bool {
        self.changed_at.is_some()
    }

    pub fn should_reload(&self, debounce: Duration) -> bool {
        self.changed_at
            .is_some_and(|changed_at| self.is_first_load || changed_at.elapsed() >= debounce)
    }

    pub fn replace(&mut self, items: Vec<HistoryItem>, has_more: bool) {
        self.items = items;
        self.has_more = has_more;
        self.selected = 0;
        self.changed_at = None;
        self.is_first_load = false;
    }

    pub fn append(&mut self, items: Vec<HistoryItem>, has_more: bool) {
        for item in items {
            let is_known = self
                .items
                .iter()
                .any(|existing| existing.metadata.hash == item.metadata.hash);
            if !is_known {
                self.items.push(item);
            }
        }
        self.has_more = has_more;
    }

    pub fn next(&mut self, step: usize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = self.selected.saturating_add(step).min(last);
    }

    pub fn previous(&mut self, step: usize) {
        self.selected = self.selected.saturating_sub(step);
    }

    pub fn remove_selected(&mut self) {
        if self.selected < self.items.len() {
            self.items.remove(self.selected);
            for item in &mut self.items[self.selected..] {
                item.offset -= 1;
            }
            self.selected = self.selected.min(self.items.len().saturating_sub(1));
        }
    }

    pub fn selected_item(&self) -> Option<&HistoryItem> {
        self.items.get(self.selected)
    }
}

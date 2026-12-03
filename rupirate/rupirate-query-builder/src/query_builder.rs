use std::cmp::Ordering;

use serde::Serialize;

use crate::params::{FilterValue, QueryParams, SortDir};

/// A filter an API consumer may use: a name plus a predicate over an item
/// and the requested filter value.
///
/// Build with the helpers — [`AllowedFilter::exact`] for equality,
/// [`AllowedFilter::partial`] for substring matches, or
/// [`AllowedFilter::custom`] for anything else (ranges, relations, ...).
pub type FilterPredicate<T> = Box<dyn Fn(&T, &FilterValue) -> bool + Send + Sync>;

pub struct AllowedFilter<T> {
    name: String,
    predicate: FilterPredicate<T>,
}

impl<T> AllowedFilter<T> {
    /// Exact match against a string field: `filter[name]=taylor`.
    /// A comma-separated value (`filter[name]=a,b`) matches any of them.
    pub fn exact(
        name: impl Into<String>,
        accessor: impl Fn(&T) -> &str + Send + Sync + 'static,
    ) -> Self {
        Self::custom(name, move |item, value| {
            let actual = accessor(item);
            match value {
                FilterValue::Single(v) => actual == v,
                FilterValue::List(values) => values.iter().any(|v| actual == v),
                FilterValue::Op { .. } => false,
            }
        })
    }

    /// Case-insensitive substring match: `filter[title]=rust`.
    pub fn partial(
        name: impl Into<String>,
        accessor: impl Fn(&T) -> &str + Send + Sync + 'static,
    ) -> Self {
        Self::custom(name, move |item, value| match value {
            FilterValue::Single(v) | FilterValue::Op { value: v, .. } => {
                accessor(item).to_lowercase().contains(&v.to_lowercase())
            }
            FilterValue::List(values) => values
                .iter()
                .any(|v| accessor(item).to_lowercase().contains(&v.to_lowercase())),
        })
    }

    /// A fully custom predicate. Receives the item and the parsed filter
    /// value (single, list, or operator value) and decides.
    pub fn custom(
        name: impl Into<String>,
        predicate: impl Fn(&T, &FilterValue) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            predicate: Box::new(predicate),
        }
    }

    /// The query-string name of this filter.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn matches(&self, item: &T, value: &FilterValue) -> bool {
        (self.predicate)(item, value)
    }
}

/// A sort an API consumer may use: a name plus a comparator.
///
/// [`AllowedSort::by_key`] sorts by an `Ord` key; [`AllowedSort::custom`]
/// takes any comparator.
pub type SortComparator<T> = Box<dyn Fn(&T, &T) -> Ordering + Send + Sync>;

pub struct AllowedSort<T> {
    name: String,
    compare: SortComparator<T>,
}

impl<T> AllowedSort<T> {
    /// Sort by an `Ord` key extracted from the item.
    pub fn by_key<K: Ord>(
        name: impl Into<String>,
        key: impl Fn(&T) -> K + Send + Sync + 'static,
    ) -> Self {
        Self::custom(name, move |a, b| key(a).cmp(&key(b)))
    }

    /// Sort with a custom comparator.
    pub fn custom(
        name: impl Into<String>,
        compare: impl Fn(&T, &T) -> Ordering + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            compare: Box::new(compare),
        }
    }

    /// The query-string name of this sort.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn compare(&self, a: &T, b: &T) -> Ordering {
        (self.compare)(a, b)
    }
}

/// One page of results, JSON-ready.
#[derive(Clone, Debug, Serialize)]
pub struct Page<T: Serialize> {
    /// The items on this page.
    pub data: Vec<T>,
    /// Total items across all pages (after filtering).
    pub total: usize,
    /// Current page number (1-based).
    pub page: u32,
    /// Items per page.
    pub per_page: u32,
    /// Last page number.
    pub last_page: u32,
    /// Includes the request asked for (and that were allowed).
    pub includes: Vec<String>,
}

impl<T: Serialize> Page<T> {
    /// `true` when there is a next page.
    pub fn has_next(&self) -> bool {
        self.page < self.last_page
    }

    /// `true` when there is a previous page.
    pub fn has_prev(&self) -> bool {
        self.page > 1
    }
}

/// Apply Spatie-style query params to a collection.
///
/// Unknown filters and sorts are ignored (documented deviation from the
/// PHP package, which throws — public APIs should not 500 on a typo'd
/// query param).
pub struct QueryBuilder<T> {
    items: Vec<T>,
    allowed_filters: Vec<AllowedFilter<T>>,
    allowed_sorts: Vec<AllowedSort<T>>,
    allowed_includes: Vec<String>,
    default_page_size: u32,
    max_page_size: u32,
}

impl<T> QueryBuilder<T> {
    /// Start from a collection (e.g. models loaded from the database).
    pub fn new(items: Vec<T>) -> Self {
        Self {
            items,
            allowed_filters: Vec::new(),
            allowed_sorts: Vec::new(),
            allowed_includes: Vec::new(),
            default_page_size: 15,
            max_page_size: 100,
        }
    }

    /// Filters the request may use.
    pub fn allowed_filters(mut self, filters: impl Into<Vec<AllowedFilter<T>>>) -> Self {
        self.allowed_filters = filters.into();
        self
    }

    /// Sorts the request may use.
    pub fn allowed_sorts(mut self, sorts: impl Into<Vec<AllowedSort<T>>>) -> Self {
        self.allowed_sorts = sorts.into();
        self
    }

    /// Includes the request may ask for (returned on the page so the
    /// handler knows what to load).
    pub fn allowed_includes(
        mut self,
        includes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowed_includes = includes.into_iter().map(Into::into).collect();
        self
    }

    /// Default page size when `page[size]` is absent.
    pub fn default_page_size(mut self, size: u32) -> Self {
        self.default_page_size = size.max(1);
        self
    }

    /// Hard cap on `page[size]`.
    pub fn max_page_size(mut self, size: u32) -> Self {
        self.max_page_size = size.max(1);
        self
    }

    /// Filter + sort, without pagination.
    pub fn get(mut self, params: &QueryParams) -> Vec<T> {
        self.apply(params);
        self.items
    }

    /// Filter + sort + paginate.
    pub fn paginate(mut self, params: &QueryParams) -> Page<T>
    where
        T: Serialize + Clone,
    {
        self.apply(params);
        let total = self.items.len();
        let per_page = params
            .page_size
            .unwrap_or(self.default_page_size)
            .clamp(1, self.max_page_size);
        let last_page = (total as u32).div_ceil(per_page).max(1);
        let page = params.page_number.clamp(1, last_page);
        let start = ((page - 1) * per_page) as usize;
        let end = (start + per_page as usize).min(total);
        let data = self.items[start..end].to_vec();
        Page {
            data,
            total,
            page,
            per_page,
            last_page,
            includes: self.requested_includes(params),
        }
    }

    fn apply(&mut self, params: &QueryParams) {
        for (name, values) in &params.filters {
            if let Some(filter) = self.allowed_filters.iter().find(|f| f.name() == name) {
                for value in values {
                    self.items.retain(|item| filter.matches(item, value));
                }
            }
        }
        // Apply sorts in reverse priority order so the first sort wins
        // (stable sort: later sorts are tie-breakers).
        for (name, dir) in params.sorts.iter().rev() {
            if let Some(sort) = self.allowed_sorts.iter().find(|s| s.name() == name) {
                match dir {
                    SortDir::Asc => self.items.sort_by(|a, b| sort.compare(a, b)),
                    SortDir::Desc => self.items.sort_by(|a, b| sort.compare(b, a)),
                }
            }
        }
    }

    fn requested_includes(&self, params: &QueryParams) -> Vec<String> {
        params
            .includes
            .iter()
            .filter(|name| self.allowed_includes.iter().any(|a| a == *name))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::QueryParams;

    #[derive(Clone, Debug, serde::Serialize, PartialEq)]
    struct Post {
        id: i64,
        title: String,
        votes: i64,
    }

    fn posts() -> Vec<Post> {
        vec![
            Post {
                id: 1,
                title: "Rust basics".into(),
                votes: 10,
            },
            Post {
                id: 2,
                title: "Laravel Rust".into(),
                votes: 42,
            },
            Post {
                id: 3,
                title: "Rust async".into(),
                votes: 7,
            },
            Post {
                id: 4,
                title: "Cooking with Rust".into(),
                votes: 42,
            },
        ]
    }

    fn builder() -> QueryBuilder<Post> {
        QueryBuilder::new(posts())
            .allowed_filters([
                AllowedFilter::exact("title", |p: &Post| p.title.as_str()),
                AllowedFilter::partial("q", |p: &Post| p.title.as_str()),
                AllowedFilter::custom("votes", |p: &Post, v: &FilterValue| match v {
                    FilterValue::Op { op, value } => {
                        let n: i64 = value.parse().unwrap_or(0);
                        use crate::params::FilterOp::*;
                        match op {
                            Gt => p.votes > n,
                            Ge => p.votes >= n,
                            Lt => p.votes < n,
                            Le => p.votes <= n,
                            Eq => p.votes == n,
                            Ne => p.votes != n,
                            _ => false,
                        }
                    }
                    FilterValue::Single(value) => p.votes == value.parse().unwrap_or(i64::MIN),
                    FilterValue::List(values) => values
                        .iter()
                        .any(|v| p.votes == v.parse().unwrap_or(i64::MIN)),
                }),
            ])
            .allowed_sorts([
                AllowedSort::by_key("id", |p: &Post| p.id),
                AllowedSort::by_key("votes", |p: &Post| p.votes),
            ])
            .allowed_includes(["author"])
    }

    #[test]
    fn exact_filter_matches() {
        let params = QueryParams::from_query_str("filter[title]=Laravel Rust");
        let result = builder().get(&params);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, 2);
    }

    #[test]
    fn partial_filter_matches_substrings() {
        let params = QueryParams::from_query_str("filter[q]=rust");
        let result = builder().get(&params);
        assert_eq!(result.len(), 4);
        let params = QueryParams::from_query_str("filter[q]=async");
        let result = builder().get(&params);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, 3);
    }

    #[test]
    fn operator_filter_applies_ranges() {
        let params = QueryParams::from_query_str("filter[votes][gt]=10");
        let result = builder().get(&params);
        assert_eq!(result.iter().map(|p| p.id).collect::<Vec<_>>(), vec![2, 4]);
    }

    #[test]
    fn unknown_filters_and_sorts_are_ignored() {
        let params = QueryParams::from_query_str("filter[nope]=x&sort=-nope");
        let result = builder().get(&params);
        assert_eq!(result.len(), 4);
    }

    #[test]
    fn sorts_apply_in_order_with_first_winning() {
        let params = QueryParams::from_query_str("sort=-votes,id");
        let result = builder().get(&params);
        assert_eq!(
            result.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![2, 4, 1, 3]
        );
    }

    #[test]
    fn pagination_slices_and_reports_meta() {
        let params = QueryParams::from_query_str("page[number]=2&page[size]=2");
        let page = builder().paginate(&params);
        assert_eq!(page.total, 4);
        assert_eq!(page.page, 2);
        assert_eq!(page.per_page, 2);
        assert_eq!(page.last_page, 2);
        assert_eq!(
            page.data.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec![3, 4]
        );
        assert!(page.has_prev());
        assert!(!page.has_next());
    }

    #[test]
    fn page_size_is_clamped_to_the_max() {
        let params = QueryParams::from_query_str("page[size]=500");
        let page = builder().max_page_size(3).paginate(&params);
        assert_eq!(page.per_page, 3);
        assert_eq!(page.data.len(), 3);
    }

    #[test]
    fn only_allowed_includes_are_reported() {
        let params = QueryParams::from_query_str("include=author,secret");
        let page = builder().paginate(&params);
        assert_eq!(page.includes, vec!["author"]);
    }
}

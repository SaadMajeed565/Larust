use std::collections::HashMap;

/// A comparison operator from `filter[field][op]=value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Like,
    In,
    NotIn,
}

impl FilterOp {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "eq" => Self::Eq,
            "ne" | "!=" => Self::Ne,
            "gt" => Self::Gt,
            "ge" | "gte" => Self::Ge,
            "lt" => Self::Lt,
            "le" | "lte" => Self::Le,
            "like" => Self::Like,
            "in" => Self::In,
            "not_in" | "notin" => Self::NotIn,
            _ => return None,
        })
    }
}

/// One filter value from the query string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterValue {
    /// `filter[name]=taylor`
    Single(String),
    /// `filter[tags]=a,b`
    List(Vec<String>),
    /// `filter[price][gt]=5`
    Op { op: FilterOp, value: String },
}

impl FilterValue {
    /// The single value, for `Single` and `Op` variants.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            FilterValue::Single(v) | FilterValue::Op { value: v, .. } => Some(v),
            FilterValue::List(_) => None,
        }
    }

    /// Every value this filter carries.
    pub fn values(&self) -> Vec<&str> {
        match self {
            FilterValue::Single(v) | FilterValue::Op { value: v, .. } => vec![v.as_str()],
            FilterValue::List(values) => values.iter().map(String::as_str).collect(),
        }
    }

    /// The operator, if this is an `Op` value.
    pub fn op(&self) -> Option<FilterOp> {
        match self {
            FilterValue::Op { op, .. } => Some(*op),
            _ => None,
        }
    }
}

/// Sort direction from `sort=-id` (descending) or `sort=id` (ascending).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// The parsed query string of an API request, Spatie Query Builder style:
///
/// `filter[name]=taylor&filter[price][gt]=5&sort=-id,name&page[number]=2&page[size]=10&include=author&fields[posts]=title,body`
#[derive(Clone, Debug, Default)]
pub struct QueryParams {
    /// `filter[field]` values, in order.
    pub filters: HashMap<String, Vec<FilterValue>>,
    /// `sort` fields in order (`-` prefix = descending).
    pub sorts: Vec<(String, SortDir)>,
    /// `include` relation names.
    pub includes: Vec<String>,
    /// `fields[type]` sparse fieldsets.
    pub fields: HashMap<String, Vec<String>>,
    /// `page[number]`, 1-based. Defaults to 1.
    pub page_number: u32,
    /// `page[size]`; `None` means "use the configured default".
    pub page_size: Option<u32>,
}

impl QueryParams {
    /// Parse a raw query string (with or without a leading `?`).
    pub fn from_query_str(query: &str) -> Self {
        let mut params = Self {
            page_number: 1,
            ..Self::default()
        };
        let query = query.strip_prefix('?').unwrap_or(query);
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (raw_key, raw_value) = match pair.split_once('=') {
                Some((k, v)) => (k, v),
                None => (pair, ""),
            };
            let key = percent_decode(raw_key);
            let value = percent_decode(raw_value);
            params.apply(&key, &value);
        }
        params
    }

    fn apply(&mut self, key: &str, value: &str) {
        if let Some(inner) = key
            .strip_prefix("filter[")
            .and_then(|s| s.strip_suffix(']'))
        {
            let (name, op) = match inner.split_once("][") {
                Some((name, op)) => (name, FilterOp::parse(op)),
                None => (inner, None),
            };
            let filter = match op {
                Some(op) => FilterValue::Op {
                    op,
                    value: value.to_string(),
                },
                None if value.contains(',') => {
                    FilterValue::List(value.split(',').map(str::to_string).collect())
                }
                None => FilterValue::Single(value.to_string()),
            };
            self.filters
                .entry(name.to_string())
                .or_default()
                .push(filter);
        } else if key == "sort" {
            for part in value.split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                let (name, dir) = match part.strip_prefix('-') {
                    Some(name) => (name, SortDir::Desc),
                    None => (part, SortDir::Asc),
                };
                if !name.is_empty() {
                    self.sorts.push((name.to_string(), dir));
                }
            }
        } else if key == "include" {
            self.includes = split_list(value);
        } else if let Some(inner) = key
            .strip_prefix("fields[")
            .and_then(|s| s.strip_suffix(']'))
        {
            self.fields.insert(inner.to_string(), split_list(value));
        } else if key == "page[number]" {
            if let Ok(n) = value.parse::<u32>() {
                self.page_number = n.max(1);
            }
        } else if key == "page[size]" {
            if let Ok(n) = value.parse::<u32>() {
                self.page_size = Some(n.max(1));
            }
        }
    }

    /// All values for a filter, or an empty list when absent.
    pub fn filter_values(&self, name: &str) -> &[FilterValue] {
        self.filters.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The sort direction requested for a field, if any.
    pub fn sort_for(&self, name: &str) -> Option<SortDir> {
        self.sorts
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, dir)| *dir)
    }

    /// Whether `include` asked for a relation.
    pub fn wants_include(&self, name: &str) -> bool {
        self.includes.iter().any(|i| i == name)
    }
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Decode `%XX` escapes and `+` (space) in a query-string component.
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parses_filters_sorts_and_pagination() {
        let params = QueryParams::from_query_str(
            "filter[name]=taylor&filter[price][gt]=5&sort=-id,name&page[number]=2&page[size]=10",
        );
        assert_eq!(
            params.filter_values("name"),
            &[FilterValue::Single("taylor".to_string())]
        );
        assert_eq!(
            params.filter_values("price"),
            &[FilterValue::Op {
                op: FilterOp::Gt,
                value: "5".to_string()
            }]
        );
        assert_eq!(params.sort_for("id"), Some(SortDir::Desc));
        assert_eq!(params.sort_for("name"), Some(SortDir::Asc));
        assert_eq!(params.page_number, 2);
        assert_eq!(params.page_size, Some(10));
    }

    #[test]
    fn parses_includes_fields_and_comma_lists() {
        let params = QueryParams::from_query_str(
            "include=author,comments&fields[posts]=title,body&filter[tags]=rust,laravel",
        );
        assert_eq!(params.includes, vec!["author", "comments"]);
        assert_eq!(
            params.fields.get("posts").unwrap(),
            &vec!["title".to_string(), "body".to_string()]
        );
        assert_eq!(
            params.filter_values("tags"),
            &[FilterValue::List(vec![
                "rust".to_string(),
                "laravel".to_string()
            ])]
        );
    }

    #[test]
    fn percent_decoding_works() {
        let params = QueryParams::from_query_str("filter[name]=Taylor+Otwell&filter[q]=a%26b");
        assert_eq!(
            params.filter_values("name"),
            &[FilterValue::Single("Taylor Otwell".to_string())]
        );
        assert_eq!(
            params.filter_values("q"),
            &[FilterValue::Single("a&b".to_string())]
        );
    }

    #[test]
    fn empty_query_gives_defaults() {
        let params = QueryParams::from_query_str("");
        assert_eq!(params.page_number, 1);
        assert_eq!(params.page_size, None);
        assert!(params.filters.is_empty());
        assert!(params.sorts.is_empty());
    }

    proptest! {
        #[test]
        fn fuzz_query_string_parse_never_panics(s in ".*") {
            let params = QueryParams::from_query_str(&s);
            // Page numbers/sizes stay in sane ranges after parsing.
            prop_assert!(params.page_number >= 1);
            if let Some(size) = params.page_size {
                prop_assert!(size >= 1);
            }
        }
    }

}

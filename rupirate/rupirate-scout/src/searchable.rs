use serde_json::{Map, Value as Json};

/// A value that search can index: it names its index, its key, and the fields
/// a search reads. This is the standalone equivalent of Laravel Scout's
/// `Searchable` trait (`searchableAs`, `toSearchableArray`).
pub trait Searchable {
    /// The record's key in the index: an integer, or a string such as a UUID.
    fn searchable_key(&self) -> Json;

    /// The fields a search reads, by name. Only these fields are indexed;
    /// anything else on the value stays out of the index.
    fn to_searchable_array(&self) -> Map<String, Json>;

    /// The index this value belongs to. Defaults to the type's name in
    /// snake_case, pluralized (`Post` → `posts`).
    fn searchable_as(&self) -> String {
        let name = std::any::type_name::<Self>()
            .rsplit("::")
            .next()
            .unwrap_or("record");
        format!("{}s", to_snake_case(name))
    }
}

/// `CamelCase` → `snake_case`.
fn to_snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Post;

    impl Searchable for Post {
        fn searchable_key(&self) -> Json {
            Json::from(1)
        }

        fn to_searchable_array(&self) -> Map<String, Json> {
            Map::new()
        }
    }

    #[test]
    fn index_name_defaults_to_snake_case_plural() {
        assert_eq!(Post.searchable_as(), "posts");
    }

    #[test]
    fn snake_case_conversion() {
        assert_eq!(to_snake_case("BlogPost"), "blog_post");
        assert_eq!(to_snake_case("Post"), "post");
    }
}

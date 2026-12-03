//! Schema.org structured-data builders producing JSON-LD.
//!
//! Build a typed object with a small fluent API and render it as a
//! `<script type="application/ld+json">` block or a plain JSON string.
//! The types mirror the most commonly used Schema.org types; any type can
//! also be built generically with [`Thing`].
//!
//! ```rust
//! use rupirate_schema_org::{Article, Organization};
//!
//! let article = Article::new("How Counting Started")
//!     .author(Organization::new("Panda Studio"))
//!     .headline("How Counting Started")
//!     .date_published("2026-11-14");
//!
//! let json = article.to_json_ld();
//! assert!(json.contains("\"@type\":\"Article\""));
//! assert!(json.contains("How Counting Started"));
//! ```

use serde_json::{json, Map, Value};

/// Render a JSON-LD value as a `<script type="application/ld+json">`
/// block, ready to drop into an HTML page.
///
/// The serialized JSON is escaped for its script context: `</` becomes
/// `<\/` and `<!--` becomes `<\!--`, so a value containing
/// `</script>` (or an HTML comment opener) cannot close the script
/// element and inject markup. Both escapes are valid JSON — `\/` is
/// the JSON escape for `/` — so the value parses back unchanged.
pub fn script_tag(value: &Value) -> String {
    let json = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    let json = json.replace("</", "<\\/").replace("<!--", "<\\!--");
    format!("<script type=\"application/ld+json\">\n{json}\n</script>")
}

/// A generic Schema.org entity. Start from a type name and add
/// properties; nested entities are supported via [`Thing::set_value`].
#[derive(Debug, Clone)]
pub struct Thing {
    type_name: String,
    properties: Map<String, Value>,
}

impl Thing {
    /// Create an entity of the given Schema.org type, e.g. `"Article"`.
    pub fn new(type_name: impl Into<String>) -> Self {
        Self {
            type_name: type_name.into(),
            properties: Map::new(),
        }
    }

    /// Set a string property.
    pub fn set(mut self, name: &str, value: impl Into<String>) -> Self {
        self.properties
            .insert(name.to_string(), Value::String(value.into()));
        self
    }

    /// Set a property to an arbitrary JSON value.
    pub fn set_value(mut self, name: &str, value: Value) -> Self {
        self.properties.insert(name.to_string(), value);
        self
    }

    /// Set a property to a nested entity.
    pub fn set_thing(mut self, name: &str, thing: Thing) -> Self {
        self.properties.insert(name.to_string(), thing.to_value());
        self
    }

    /// Set a property to a list of nested entities.
    pub fn set_things(mut self, name: &str, things: Vec<Thing>) -> Self {
        let values: Vec<Value> = things.into_iter().map(|t| t.to_value()).collect();
        self.properties.insert(name.to_string(), Value::Array(values));
        self
    }

    /// The entity as a JSON value, including `@context` and `@type`.
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert(
            "@context".to_string(),
            Value::String("https://schema.org".to_string()),
        );
        map.insert(
            "@type".to_string(),
            Value::String(self.type_name.clone()),
        );
        for (k, v) in &self.properties {
            map.insert(k.clone(), v.clone());
        }
        Value::Object(map)
    }

    /// The entity as a JSON-LD string (compact).
    pub fn to_json_ld(&self) -> String {
        serde_json::to_string(&self.to_value()).expect("Thing always serializes")
    }

    /// The entity as a `<script type="application/ld+json">` block.
    pub fn to_script_tag(&self) -> String {
        script_tag(&self.to_value())
    }
}

/// An `Article` (news article, blog post, etc.).
#[derive(Debug, Clone)]
pub struct Article {
    inner: Thing,
}

impl Article {
    /// Create an article with a headline.
    pub fn new(headline: impl Into<String>) -> Self {
        Self {
            inner: Thing::new("Article").set("headline", headline),
        }
    }

    /// Set the headline.
    pub fn headline(mut self, headline: impl Into<String>) -> Self {
        self.inner = self.inner.set("headline", headline);
        self
    }

    /// Set the author (an organization or person entity).
    pub fn author(mut self, author: impl Into<Thing>) -> Self {
        self.inner = self.inner.set_thing("author", author.into());
        self
    }

    /// Set the publication date (ISO 8601, e.g. `"2026-11-14"`).
    pub fn date_published(mut self, date: impl Into<String>) -> Self {
        self.inner = self.inner.set("datePublished", date);
        self
    }

    /// Set the date the article was last modified.
    pub fn date_modified(mut self, date: impl Into<String>) -> Self {
        self.inner = self.inner.set("dateModified", date);
        self
    }

    /// Set a short description / summary.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.inner = self.inner.set("description", description);
        self
    }

    /// Set the article body.
    pub fn article_body(mut self, body: impl Into<String>) -> Self {
        self.inner = self.inner.set("articleBody", body);
        self
    }

    /// Set the main image URL.
    pub fn image(mut self, url: impl Into<String>) -> Self {
        self.inner = self.inner.set("image", url);
        self
    }

    /// Set the publisher entity.
    pub fn publisher(mut self, publisher: impl Into<Thing>) -> Self {
        self.inner = self.inner.set_thing("publisher", publisher.into());
        self
    }

    /// The article as a JSON value.
    pub fn to_value(&self) -> Value {
        self.inner.to_value()
    }

    /// The article as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        self.inner.to_json_ld()
    }

    /// The article as a `<script>` block.
    pub fn to_script_tag(&self) -> String {
        self.inner.to_script_tag()
    }
}

impl From<Article> for Thing {
    fn from(article: Article) -> Self {
        article.inner
    }
}

/// An `Organization`.
#[derive(Debug, Clone)]
pub struct Organization {
    inner: Thing,
}

impl Organization {
    /// Create an organization with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            inner: Thing::new("Organization").set("name", name),
        }
    }

    /// Set the organization's website URL.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.inner = self.inner.set("url", url);
        self
    }

    /// Set the logo URL.
    pub fn logo(mut self, url: impl Into<String>) -> Self {
        self.inner = self.inner.set("logo", url);
        self
    }

    /// Add a social profile URL (`sameAs`).
    pub fn same_as(mut self, url: impl Into<String>) -> Self {
        let existing = self
            .inner
            .properties
            .get("sameAs")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut urls = existing;
        urls.push(Value::String(url.into()));
        self.inner = self.inner.set_value("sameAs", Value::Array(urls));
        self
    }

    /// The organization as a JSON value.
    pub fn to_value(&self) -> Value {
        self.inner.to_value()
    }

    /// The organization as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        self.inner.to_json_ld()
    }

    /// The organization as a `<script>` block.
    pub fn to_script_tag(&self) -> String {
        self.inner.to_script_tag()
    }
}

impl From<Organization> for Thing {
    fn from(org: Organization) -> Self {
        org.inner
    }
}

/// A `Person`.
#[derive(Debug, Clone)]
pub struct Person {
    inner: Thing,
}

impl Person {
    /// Create a person with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            inner: Thing::new("Person").set("name", name),
        }
    }

    /// Set the person's job title.
    pub fn job_title(mut self, title: impl Into<String>) -> Self {
        self.inner = self.inner.set("jobTitle", title);
        self
    }

    /// Set the person's website URL.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.inner = self.inner.set("url", url);
        self
    }

    /// The person as a JSON value.
    pub fn to_value(&self) -> Value {
        self.inner.to_value()
    }

    /// The person as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        self.inner.to_json_ld()
    }
}

impl From<Person> for Thing {
    fn from(person: Person) -> Self {
        person.inner
    }
}

/// A `Product`.
#[derive(Debug, Clone)]
pub struct Product {
    inner: Thing,
}

impl Product {
    /// Create a product with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            inner: Thing::new("Product").set("name", name),
        }
    }

    /// Set the product description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.inner = self.inner.set("description", description);
        self
    }

    /// Set the product image URL.
    pub fn image(mut self, url: impl Into<String>) -> Self {
        self.inner = self.inner.set("image", url);
        self
    }

    /// Set the brand name.
    pub fn brand(mut self, brand: impl Into<String>) -> Self {
        self.inner = self.inner.set("brand", brand);
        self
    }

    /// Set an offer (`price`, `priceCurrency`, `availability`).
    pub fn offer(mut self, price: f64, currency: &str, availability: &str) -> Self {
        let offer = json!({
            "@type": "Offer",
            "price": price,
            "priceCurrency": currency,
            "availability": format!("https://schema.org/{availability}"),
        });
        self.inner = self.inner.set_value("offers", offer);
        self
    }

    /// The product as a JSON value.
    pub fn to_value(&self) -> Value {
        self.inner.to_value()
    }

    /// The product as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        self.inner.to_json_ld()
    }
}

impl From<Product> for Thing {
    fn from(product: Product) -> Self {
        product.inner
    }
}

/// An `Event`.
#[derive(Debug, Clone)]
pub struct Event {
    inner: Thing,
}

impl Event {
    /// Create an event with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            inner: Thing::new("Event").set("name", name),
        }
    }

    /// Set the start date (ISO 8601).
    pub fn start_date(mut self, date: impl Into<String>) -> Self {
        self.inner = self.inner.set("startDate", date);
        self
    }

    /// Set the end date (ISO 8601).
    pub fn end_date(mut self, date: impl Into<String>) -> Self {
        self.inner = self.inner.set("endDate", date);
        self
    }

    /// Set the location name.
    pub fn location(mut self, location: impl Into<String>) -> Self {
        self.inner = self.inner.set("location", location);
        self
    }

    /// Set the event description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.inner = self.inner.set("description", description);
        self
    }

    /// The event as a JSON value.
    pub fn to_value(&self) -> Value {
        self.inner.to_value()
    }

    /// The event as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        self.inner.to_json_ld()
    }
}

impl From<Event> for Thing {
    fn from(event: Event) -> Self {
        event.inner
    }
}

/// A `BreadcrumbList` for navigation breadcrumbs.
#[derive(Debug, Clone, Default)]
pub struct BreadcrumbList {
    items: Vec<(String, Option<String>)>,
}

impl BreadcrumbList {
    /// Start an empty breadcrumb list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a breadcrumb item with a name and optional URL.
    pub fn item(mut self, name: impl Into<String>, url: Option<&str>) -> Self {
        self.items
            .push((name.into(), url.map(|u| u.to_string())));
        self
    }

    /// The list as a JSON value.
    pub fn to_value(&self) -> Value {
        let elements: Vec<Value> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, (name, url))| {
                let mut item = json!({
                    "@type": "ListItem",
                    "position": i + 1,
                    "name": name,
                });
                if let Some(url) = url {
                    item["item"] = Value::String(url.clone());
                }
                item
            })
            .collect();
        json!({
            "@context": "https://schema.org",
            "@type": "BreadcrumbList",
            "itemListElement": elements,
        })
    }

    /// The list as a JSON-LD string.
    pub fn to_json_ld(&self) -> String {
        serde_json::to_string(&self.to_value()).expect("BreadcrumbList always serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_json_ld_has_context_type_and_fields() {
        let article = Article::new("How Counting Started")
            .author(Organization::new("Panda Studio"))
            .date_published("2026-11-14")
            .description("A short history of counting.");
        let value = article.to_value();
        assert_eq!(value["@context"], "https://schema.org");
        assert_eq!(value["@type"], "Article");
        assert_eq!(value["headline"], "How Counting Started");
        assert_eq!(value["author"]["@type"], "Organization");
        assert_eq!(value["author"]["name"], "Panda Studio");
        assert_eq!(value["datePublished"], "2026-11-14");
    }

    #[test]
    fn organization_same_as_accumulates() {
        let org = Organization::new("Acme")
            .url("https://acme.example")
            .same_as("https://twitter.com/acme")
            .same_as("https://github.com/acme");
        let value = org.to_value();
        assert_eq!(value["sameAs"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn product_offer_is_nested() {
        let product = Product::new("Widget")
            .brand("Acme")
            .offer(19.99, "USD", "InStock");
        let value = product.to_value();
        assert_eq!(value["offers"]["@type"], "Offer");
        assert_eq!(value["offers"]["price"], 19.99);
        assert_eq!(value["offers"]["priceCurrency"], "USD");
        assert_eq!(
            value["offers"]["availability"],
            "https://schema.org/InStock"
        );
    }

    #[test]
    fn generic_thing_sets_arbitrary_properties() {
        let thing = Thing::new("Movie")
            .set("name", "Example")
            .set_value("rating", json!({"@type": "Rating", "ratingValue": 4.5}));
        let value = thing.to_value();
        assert_eq!(value["@type"], "Movie");
        assert_eq!(value["rating"]["ratingValue"], 4.5);
    }

    #[test]
    fn script_tag_wraps_json_ld() {
        let tag = Article::new("Title").to_script_tag();
        assert!(tag.starts_with("<script type=\"application/ld+json\">"));
        assert!(tag.ends_with("</script>"));
        assert!(tag.contains("\"@type\": \"Article\""));
    }

    #[test]
    fn script_tag_cannot_be_broken_out_of() {
        // SECURITY (Phase 3): a value containing </script> must not close
        // the script element — that is script injection into the page.
        // The escaped form <\/ is still valid JSON and parses back to </.
        let tag = Article::new("</script><script>alert(1)</script>").to_script_tag();
        let inner = tag
            .strip_prefix("<script type=\"application/ld+json\">\n")
            .and_then(|t| t.strip_suffix("\n</script>"))
            .expect("script_tag shape");
        assert!(!inner.contains("</script"), "breakout survived: {tag}");
        assert!(!inner.contains("<!--"), "comment breakout survived: {tag}");
        let parsed: Value = serde_json::from_str(inner).expect("escaped JSON must parse");
        assert_eq!(
            parsed["headline"],
            "</script><script>alert(1)</script>",
            "round-trip value must be unchanged"
        );
    }

    #[test]
    fn breadcrumb_list_positions_items() {
        let crumbs = BreadcrumbList::new()
            .item("Home", Some("https://example.com/"))
            .item("Blog", Some("https://example.com/blog"))
            .item("Post", None);
        let value = crumbs.to_value();
        assert_eq!(value["@type"], "BreadcrumbList");
        let items = value["itemListElement"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["position"], 1);
        assert_eq!(items[2]["name"], "Post");
        assert!(items[2].get("item").is_none());
    }

    #[test]
    fn event_and_person_build() {
        let event = Event::new("Launch")
            .start_date("2026-12-15T10:00:00Z")
            .location("Main Hall");
        assert_eq!(event.to_value()["startDate"], "2026-12-15T10:00:00Z");
        let person = Person::new("Ada").job_title("Engineer");
        assert_eq!(person.to_value()["jobTitle"], "Engineer");
    }
}

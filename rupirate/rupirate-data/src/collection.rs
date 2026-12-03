use std::ops::Deref;

use serde_json::Value;

use crate::{Data, ValidationErrors};

/// A typed list of data objects, with the same JSON and validation
/// helpers as a single object.
///
/// ```rust
/// use rupirate_data::{Data, DataCollection};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct TagData { name: String }
/// impl Data for TagData {}
///
/// let tags = DataCollection::from_vec(vec![
///     TagData { name: "rust".into() },
///     TagData { name: "laravel".into() },
/// ]);
/// assert_eq!(tags.to_json().unwrap(), r#"[{"name":"rust"},{"name":"laravel"}]"#);
/// ```
#[derive(Clone, Debug)]
pub struct DataCollection<T: Data> {
    items: Vec<T>,
}

impl<T: Data> Default for DataCollection<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T: Data> DataCollection<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_vec(items: Vec<T>) -> Self {
        Self { items }
    }

    /// Deserialize a JSON array of objects.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        Ok(Self {
            items: serde_json::from_str(json)?,
        })
    }

    pub fn push(&mut self, item: T) {
        self.items.push(item);
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn into_vec(self) -> Vec<T> {
        self.items
    }

    /// Every item as a JSON value.
    pub fn to_values(&self) -> Vec<Value> {
        self.items.iter().map(Data::to_value).collect()
    }

    /// Serialize the whole list to a JSON array.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.items)
    }

    /// Validate every item. Failures are prefixed with the item's index
    /// (`items.0.name`), so they read like Laravel's `items.*.name`.
    pub fn validate_all(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        for (index, item) in self.items.iter().enumerate() {
            if let Err(item_errors) = item.validate() {
                errors.merge(item_errors.prefixed(&format!("items.{index}")));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Map every item.
    pub fn map<U, F: FnMut(&T) -> U>(&self, f: F) -> Vec<U> {
        self.items.iter().map(f).collect()
    }

    /// Keep the items that pass the predicate.
    pub fn filter<F: FnMut(&T) -> bool>(&self, mut f: F) -> Self
    where
        T: Clone,
    {
        Self {
            items: self.items.iter().filter(|item| f(item)).cloned().collect(),
        }
    }
}

impl<T: Data> Deref for DataCollection<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<T: Data> IntoIterator for DataCollection<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

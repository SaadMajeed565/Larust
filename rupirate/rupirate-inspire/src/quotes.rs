use laravel::container::Inject;
use laravel::view::{data, view, View};

/// A small library of inspirational quotes.
pub struct Quotes {
    quotes: Vec<&'static str>,
    /// Whether the page shows the "Inspire" heading.
    pub header: bool,
}

impl Quotes {
    pub fn new(header: bool) -> Self {
        Self {
            quotes: vec![
                "The only way to do great work is to love what you do. — Steve Jobs",
                "Simplicity is the soul of efficiency. — Austin Freeman",
                "First, solve the problem. Then, write the code. — John Johnson",
                "Talk is cheap. Show me the code. — Linus Torvalds",
                "Make it work, make it right, make it fast. — Kent Beck",
            ],
            header,
        }
    }

    /// All quotes, in order.
    pub fn all(&self) -> &[&'static str] {
        &self.quotes
    }

    /// A quote picked by the current time, so the page varies without a
    /// random-number dependency.
    pub fn random(&self) -> &'static str {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.quotes[(secs as usize) % self.quotes.len()]
    }
}

/// Show a random inspirational quote at `GET /inspire`.
pub async fn inspire(quotes: Inject<Quotes>) -> View {
    let quote = quotes.random();
    let header = quotes.header;
    view("inspire::quote", data! { quote, header })
}

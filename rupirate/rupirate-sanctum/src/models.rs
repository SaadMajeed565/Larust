use laravel::model::model;
use laravel::time::Timestamp;

/// A personal access token, stored in the `personal_access_tokens` table.
///
/// Only the **hash** of the token's secret is stored (`token`). The
/// plaintext token (`{id}|{secret}`) is shown once, when it is created,
/// and cannot be recovered afterwards — exactly like Laravel Sanctum.
///
/// `tokenable_id` holds the owning user's id serialized the way the
/// framework's session stores ids: a plain string for string ids, JSON
/// for anything else. `abilities` holds a JSON array of ability names;
/// `["*"]` means every ability.
#[model]
pub struct PersonalAccessToken {
    #[key]
    pub id: i64,
    /// The owning user type, e.g. `app::models::User`.
    pub tokenable_type: String,
    /// The owning user's id, serialized (see above).
    pub tokenable_id: String,
    /// A human name for the token, e.g. `ci-deploy`.
    pub name: String,
    /// The SHA-256 hex of the token's secret part. Never the plaintext.
    /// Skipped by serde, so the hash never leaves the server in a JSON
    /// response by mistake (the `#[model]` macro derives `Serialize`).
    /// Note the macro also derives `Debug`, which cannot be overridden
    /// in this crate — never `{:?}` a token into a log line.
    #[serde(skip)]
    pub token: String,
    /// Abilities as a JSON array, e.g. `["read","write"]` or `["*"]`.
    pub abilities: String,
    /// When the token was last used to authenticate a request.
    pub last_used_at: Option<Timestamp>,
    /// When the token stops working, or `None` for no expiry.
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PersonalAccessToken {
    /// The token's abilities, parsed from JSON. Unparsable data means no
    /// abilities (fail-closed), and the corruption is logged so it is
    /// visible instead of silently masking a broken row.
    pub fn abilities_list(&self) -> Vec<String> {
        match serde_json::from_str(&self.abilities) {
            Ok(abilities) => abilities,
            Err(_) => {
                log::warn!(
                    "sanctum: token {} has unparsable abilities JSON; treating as no abilities",
                    self.id
                );
                Vec::new()
            }
        }
    }

    /// Whether the token grants `ability` (`*` grants everything).
    pub fn can(&self, ability: &str) -> bool {
        self.abilities_list()
            .iter()
            .any(|granted| granted == "*" || granted == ability)
    }

    /// Whether the token grants every ability in `abilities`. An empty
    /// list grants nothing: a gate with no requirements is a gate that
    /// is always closed, never always open.
    pub fn can_all(&self, abilities: &[String]) -> bool {
        !abilities.is_empty() && abilities.iter().all(|ability| self.can(ability))
    }

    /// Whether the token grants at least one ability in `abilities`.
    pub fn can_any(&self, abilities: &[String]) -> bool {
        abilities.iter().any(|ability| self.can(ability))
    }

    /// Whether the token has expired. Tokens without an expiry never do.
    pub fn is_expired(&self) -> bool {
        match self.expires_at {
            Some(expires_at) => expires_at <= Timestamp::now(),
            None => false,
        }
    }
}

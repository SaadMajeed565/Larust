use laravel::config::Section;

/// Data-object defaults for the app.
#[derive(Clone, Debug, Section)]
pub struct DataConfig {
    /// When true, [`crate::DataService::decode`] and `decode_json`
    /// validate the decoded value against the type's rules and fail
    /// instead of returning an invalid object.
    #[env("DATA_VALIDATE_ON_DECODE", default = false)]
    pub validate_on_decode: bool,
}

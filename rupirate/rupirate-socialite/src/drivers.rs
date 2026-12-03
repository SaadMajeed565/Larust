//! OAuth drivers: one per provider. The framework already ships Google,
//! GitHub, and Microsoft; this package adds Facebook.

pub mod facebook;

pub use facebook::Facebook;

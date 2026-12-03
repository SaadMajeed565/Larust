//! Suspicious Login — detect logins from new devices or locations.
//!
//! Spatie `spatie/laravel-suspicious-login` style: remember the devices
//! and networks each user logs in from; flag anything new.
//!
//! ```ignore
//! use rupirate_suspicious_login::{LoginContext, SuspiciousLogin};
//!
//! let verdict = login.check_and_record("user-42", &LoginContext::new(ip, user_agent));
//! if verdict.is_suspicious() {
//!     // notify the user / ask for verification
//! }
//! ```

pub mod commands;
pub mod config;
pub mod provider;
pub mod suspicious_login;

pub use config::SuspiciousLoginConfig;
pub use provider::SuspiciousLoginServiceProvider;
pub use suspicious_login::{
    LoginContext, LoginRecord, LoginStore, SuspiciousLogin, SuspiciousLoginDetected, Verdict,
};

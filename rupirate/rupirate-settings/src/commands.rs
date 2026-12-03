//! Console commands: `settings:list`, `settings:get`, `settings:set`,
//! `settings:forget`.

use laravel::console::{clap, command, Console};
use laravel::container::Inject;

use crate::settings::Settings;

/// List every setting as `key = value`.
#[derive(clap::Parser)]
#[command(name = "settings:list", about = "List all settings")]
pub struct ListSettings;

#[command]
impl ListSettings {
    async fn handle(
        self,
        console: &mut Console,
        settings: Inject<Settings>,
    ) -> laravel::Result<()> {
        let all = settings.all().await?;
        if all.is_empty() {
            console.info("No settings stored yet.");
            return Ok(());
        }
        let mut keys: Vec<_> = all.keys().collect();
        keys.sort();
        for key in keys {
            console.line(format!("{key} = {}", all[key]));
        }
        Ok(())
    }
}

/// Print one setting's value as JSON.
#[derive(clap::Parser)]
#[command(name = "settings:get", about = "Print one setting's value")]
pub struct GetSetting {
    /// The setting's key, such as `site.name`.
    key: String,
}

#[command]
impl GetSetting {
    async fn handle(
        self,
        console: &mut Console,
        settings: Inject<Settings>,
    ) -> laravel::Result<()> {
        match settings.get_raw(&self.key).await? {
            Some(value) => console.line(value.to_string()),
            None => console.info(format!("Setting `{}` is not set.", self.key)),
        }
        Ok(())
    }
}

/// Store a setting. The value is parsed as JSON when it parses
/// (`settings:set site.users 42`, `settings:set site.open true`,
/// `settings:set site.tags '["a","b"]'`); otherwise it's stored as a string.
#[derive(clap::Parser)]
#[command(name = "settings:set", about = "Store a setting")]
pub struct SetSetting {
    /// The setting's key, such as `site.name`.
    key: String,
    /// The value, as JSON or a plain string.
    value: String,
}

#[command]
impl SetSetting {
    async fn handle(
        self,
        console: &mut Console,
        settings: Inject<Settings>,
    ) -> laravel::Result<()> {
        let value: serde_json::Value = serde_json::from_str(&self.value)
            .unwrap_or_else(|_| serde_json::Value::String(self.value.clone()));
        settings.set(&self.key, value).await?;
        console.info(format!("Setting `{}` stored.", self.key));
        Ok(())
    }
}

/// Delete one setting.
#[derive(clap::Parser)]
#[command(name = "settings:forget", about = "Delete a setting")]
pub struct ForgetSetting {
    /// The setting's key, such as `site.name`.
    key: String,
}

#[command]
impl ForgetSetting {
    async fn handle(
        self,
        console: &mut Console,
        settings: Inject<Settings>,
    ) -> laravel::Result<()> {
        if settings.forget(&self.key).await? {
            console.info(format!("Setting `{}` deleted.", self.key));
        } else {
            console.info(format!("Setting `{}` was not set.", self.key));
        }
        Ok(())
    }
}

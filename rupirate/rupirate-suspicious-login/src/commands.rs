use laravel::console::Console;
use laravel::container::Inject;

use crate::suspicious_login::SuspiciousLogin;

/// List the known logins (devices + networks) for a user.
#[laravel::console::command("suspicious-login:list")]
pub async fn list(
    /// The user id to list known logins for.
    user_id: String,
    console: &mut Console,
    login: Inject<SuspiciousLogin>,
) -> laravel::Result<()> {
    let known = login.known_logins(&user_id);
    if known.is_empty() {
        console.line(&format!("No known logins for {user_id}."));
        return Ok(());
    }
    let rows: Vec<[String; 4]> = known
        .iter()
        .map(|record| {
            [
                record.device.clone(),
                record.network.clone(),
                record.ip.clone(),
                format!("{} login(s)", record.count),
            ]
        })
        .collect();
    console.table(["Device", "Network", "Last IP", "Logins"], rows);
    Ok(())
}

/// Forget everything known about a user (their next login is the baseline).
#[laravel::console::command("suspicious-login:forget")]
pub async fn forget(
    /// The user id to forget.
    user_id: String,
    console: &mut Console,
    login: Inject<SuspiciousLogin>,
) -> laravel::Result<()> {
    login.forget_user(&user_id);
    console.success(&format!("Forgot known logins for {user_id}."));
    Ok(())
}

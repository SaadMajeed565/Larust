use std::net::IpAddr;

use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use rupirate_suspicious_login::{
    LoginContext, SuspiciousLogin, SuspiciousLoginConfig, SuspiciousLoginDetected,
    SuspiciousLoginServiceProvider, Verdict,
};

const CHROME_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";
const FIREFOX_WIN: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:121.0) Gecko/20100101 Firefox/121.0";

/// Minimal test application: testing env + the suspicious-login provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(SuspiciousLoginServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn suspicious_login_service_is_registered(app: Application) {
    let login = app.resolve::<SuspiciousLogin>().await;
    assert!(login.known_logins("user-1").is_empty());
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<SuspiciousLoginConfig>();
    assert!(config.notify_on_suspicious);
    assert_eq!(config.max_known_per_user, 10);
}

#[laravel::test(app = create)]
async fn new_device_is_suspicious_through_the_service(app: Application) {
    let login = app.resolve::<SuspiciousLogin>().await;
    let ip: IpAddr = "203.0.113.10".parse().unwrap();
    login.check_and_record("user-1", &LoginContext::new(ip, CHROME_MAC));
    let verdict = login.check(
        "user-1",
        &LoginContext::new(ip, FIREFOX_WIN),
    );
    assert!(matches!(verdict, Verdict::NewDevice { .. }));
}

#[laravel::test(app = create)]
async fn suspicious_login_dispatches_an_event(app: Application) {
    let fake = laravel::event::fake();
    let login = app.resolve::<SuspiciousLogin>().await;
    let ip: IpAddr = "203.0.113.10".parse().unwrap();
    login.check_and_record("user-1", &LoginContext::new(ip, CHROME_MAC));
    // A new network for the same user is suspicious.
    let other_ip: IpAddr = "198.51.100.7".parse().unwrap();
    let verdict = login.check_and_record("user-1", &LoginContext::new(other_ip, CHROME_MAC));
    assert!(verdict.is_suspicious());
    let dispatched = fake.dispatched::<SuspiciousLoginDetected>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].user_id, "user-1");
}

#[laravel::test(app = create)]
async fn list_and_forget_commands_work(app: Application) {
    let login = app.resolve::<SuspiciousLogin>().await;
    let ip: IpAddr = "203.0.113.10".parse().unwrap();
    login.check_and_record("user-1", &LoginContext::new(ip, CHROME_MAC));

    app.command("suspicious-login:list user-1")
        .await
        .assert_successful()
        .assert_output_contains("Chrome on macOS")
        .assert_output_contains("203.0.113.0/24");

    app.command("suspicious-login:forget user-1")
        .await
        .assert_successful()
        .assert_error_output_contains("Forgot known logins");
    assert!(login.known_logins("user-1").is_empty());
}

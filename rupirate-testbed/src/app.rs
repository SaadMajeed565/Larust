use std::sync::Arc;

use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};
use rupirate_activitylog::ActivityLogServiceProvider;
use rupirate_analytics::AnalyticsServiceProvider;
use rupirate_backup::BackupServiceProvider;
use rupirate_cashier::CashierServiceProvider;
use rupirate_data::DataServiceProvider;
use rupirate_dompdf::DompdfServiceProvider;
use rupirate_excel::ExcelServiceProvider;
use rupirate_feed::{Feed, FeedItem, FeedRegistry};
use rupirate_health::{Check, CheckResult, Health, HealthServiceProvider};
use rupirate_honeypot::HoneypotServiceProvider;
use rupirate_image::ImageServiceProvider;
use rupirate_inspire::InspireServiceProvider;
use rupirate_mailcoach_mailer::MailcoachMailerServiceProvider;
use rupirate_mailcoach_sdk::MailcoachSdkServiceProvider;
use rupirate_markdown::MarkdownServiceProvider;
use rupirate_medialibrary::MediaLibraryServiceProvider;
use rupirate_missing_page_redirector::{
    MissingPageRedirectorServiceProvider, RedirectRule, Redirector,
};
use rupirate_og_image::OgImageServiceProvider;
use rupirate_package_tools::PackageToolsServiceProvider;
use rupirate_passport::PassportServiceProvider;
use rupirate_pdf::PdfServiceProvider;
use rupirate_permission::PermissionServiceProvider;
use rupirate_query_builder::QueryBuilderServiceProvider;
use rupirate_response_cache::ResponseCacheServiceProvider;
use rupirate_sanctum::{SanctumGuard, SanctumServiceProvider};
use rupirate_schedule_monitor::ScheduleMonitorServiceProvider;
use rupirate_scout::ScoutServiceProvider;
use rupirate_scramble::ScrambleServiceProvider;
use rupirate_settings::SettingsServiceProvider;
use rupirate_site_search::{SiteSearch, SiteSearchServiceProvider};
use rupirate_sitemap::{Sitemap, SitemapServiceProvider};
use rupirate_socialite::SocialiteServiceProvider;
use rupirate_suspicious_login::SuspiciousLoginServiceProvider;
use rupirate_tags::{DbTagStore, TagService, TagsConfig, TagsServiceProvider};
use rupirate_tenancy::TenancyServiceProvider;
use rupirate_translatable::TranslatableServiceProvider;

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::{Post, User};
use crate::routes;
use crate::social::{MockDriver, MockOAuthConfig};

/// Custom health check: the blog must have at least one published post.
pub struct PostsExistCheck;

impl Check for PostsExistCheck {
    fn name(&self) -> &str {
        "posts"
    }

    fn run(&self) -> std::pin::Pin<Box<dyn Future<Output = CheckResult> + Send + '_>> {
        Box::pin(async move {
            match Post::query().count().await {
                Ok(0) => CheckResult::warning("posts", "No posts seeded yet."),
                Ok(n) => CheckResult::ok("posts", format!("{n} posts in the database."))
                    .with_details(serde_json::json!({ "count": n })),
                Err(e) => CheckResult::failed("posts", format!("Post count failed: {e}")),
            }
        })
    }
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_commands(|commands, _config| {
            // Command structs are NOT auto-discovered (only #[command] fns are);
            // the seed/dispatch commands must be registered explicitly.
            commands.add::<crate::console::seed::Seed>();
            commands.add::<crate::console::dispatch::DispatchDemo>();
            commands.add::<crate::console::index_posts::IndexPosts>();
        })
        .with_providers(|providers| {
            providers.add(ActivityLogServiceProvider);
            providers.add(AnalyticsServiceProvider);
            providers.add(BackupServiceProvider);
            providers.add(CashierServiceProvider);
            providers.add(DataServiceProvider);
            providers.add(DompdfServiceProvider);
            providers.add(ExcelServiceProvider);
            providers.add(rupirate_feed::FeedServiceProvider);
            providers.add(HealthServiceProvider);
            providers.add(HoneypotServiceProvider);
            providers.add(ImageServiceProvider);
            providers.add(InspireServiceProvider);
            providers.add(MailcoachMailerServiceProvider);
            providers.add(MailcoachSdkServiceProvider);
            providers.add(MarkdownServiceProvider);
            providers.add(MediaLibraryServiceProvider);
            providers.add(MissingPageRedirectorServiceProvider);
            providers.add(OgImageServiceProvider);
            providers.add(PackageToolsServiceProvider);
            providers.add(PassportServiceProvider);
            providers.add(PdfServiceProvider);
            providers.add(PermissionServiceProvider);
            providers.add(QueryBuilderServiceProvider);
            providers.add(ResponseCacheServiceProvider);
            providers.add(SanctumServiceProvider);
            providers.add(ScheduleMonitorServiceProvider);
            providers.add(ScoutServiceProvider);
            providers.add(ScrambleServiceProvider);
            providers.add(SettingsServiceProvider);
            providers.add(SiteSearchServiceProvider);
            providers.add(SitemapServiceProvider);
            providers.add(SocialiteServiceProvider);
            providers.add(SuspiciousLoginServiceProvider);
            providers.add(TagsServiceProvider);
            providers.add(TenancyServiceProvider);
            providers.add(TranslatableServiceProvider);
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(|services| {
            // Sanctum bearer-token guard (registered by the app, not the
            // package — see the sanctum README).
            services.singleton(|_| async move { Ok(SanctumGuard::<User>::new()) });

            // Tags: the provider registers an in-memory store; replace it
            // with the database-backed store so tags survive restarts and
            // the tags:* commands see the same data as the web handlers.
            services.singleton(|app| async move {
                Ok(TagService::with_store(
                    Arc::new(DbTagStore::new()),
                    &app.config().section::<TagsConfig>(),
                ))
            });

            // Mock OAuth driver for the local mock provider (fake creds).
            services.social().extend("mock", |config| MockDriver {
                url: config.section::<MockOAuthConfig>().url.clone(),
            });
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware)
                    // NOTE: response-cache is NOT appended to the whole web
                    // group. Its key is method+URL only, with no auth/cookie
                    // component, so a cached authed page (e.g. /dashboard)
                    // would be served to guests, and cached forms would serve
                    // a stale CSRF token. It is applied only to the public,
                    // cacheable route group in src/routes/web.rs.
                    .append(rupirate_missing_page_redirector::redirect_missing_pages);
            });
        })
        .booted(|app| async move {
            // Blog feed (static demo items: the feed builder is sync, so it
            // cannot query the database — see TESTBED.md).
            let registry = app.resolve::<FeedRegistry>().await?;
            registry.register("blog", || {
                Feed::new(
                    "Rupirate Testbed blog",
                    "Demo posts from the testbed",
                    "http://127.0.0.1:8000/blog",
                )
                .item(FeedItem::new(
                    "demo-1",
                    "Welcome to the testbed",
                    "http://127.0.0.1:8000/blog",
                ))
            });

            // Custom health check.
            let health = app.resolve::<Health>().await?;
            health.register(PostsExistCheck);

            // Old URL -> new URL (missing-page-redirector). The redirector
            // matches exactly, so the trailing-slash form needs its own rule
            // (L9: /old-blog/ 404'd while /old-blog redirected).
            let redirector = app.resolve::<Redirector>().await?;
            redirector.register(RedirectRule::new("/old-blog", "/blog"));
            redirector.register(RedirectRule::new("/old-blog/", "/blog"));

            // Sitemap (L9): the service starts empty, so seed it at boot
            // with the homepage, the blog index, and the first 1000
            // published posts — the same best-effort pattern as the
            // site-search boot index below (before the first migrate the
            // table does not exist yet and the seed is skipped).
            let sitemap = app.resolve::<Sitemap>().await?;
            sitemap.add_url_mut("/");
            sitemap.add_url_mut("/blog");

            // Seed the in-memory site-search index: it lives in this process
            // only, so it must be (re)filled at boot — the seed command and
            // `site-search:save/load` cannot fill the server's copy. Best
            // effort: before the first migrate the table does not exist yet.
            match crate::models::Post::query()
                .filter(crate::models::Post::status.eq("published"))
                .order_by(crate::models::Post::id.asc())
                .limit(1000)
                .get()
                .await
            {
                Ok(posts) => {
                    let search = app.resolve::<SiteSearch>().await?;
                    for post in &posts {
                        search.index(rupirate_site_search::Document::new(
                            format!("post-{}", post.id),
                            &post.title,
                            &post.body,
                            format!("/blog/{}", post.slug),
                        ));
                        sitemap.add_url_mut(format!("/blog/{}", post.slug));
                    }
                    tracing::info!(indexed = posts.len(), "site-search index seeded at boot");
                }
                Err(error) => {
                    tracing::warn!("site-search boot index skipped: {error}");
                }
            }

            Ok(())
        })
}

pub fn create() -> Application {
    configure().create()
}

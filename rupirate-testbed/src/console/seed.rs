use laravel::console::{Console, clap};
use laravel::model::{create, row};
use laravel::time::{Dates, ToSpan};
use rupirate_translatable::TranslatableFields;
use std::io::Write;

use crate::models::{Comment, Invoice, Post, Product, Subscription, Team, TeamUser, User};

/// Seed the testbed with messy data: 100k+ rows, unicode/emoji/RTL text,
/// very long strings, empty strings, nulls, duplicate-key attempts, and
/// malformed fixture files.
#[derive(clap::Parser)]
#[command(name = "testbed:seed")]
pub struct Seed {
    /// Number of posts to seed.
    #[arg(long, default_value_t = 100_000)]
    posts: usize,
}

#[laravel::console::command]
impl Seed {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let total_posts = self.posts;

        // --- Users (bulk insert, 100 rows) ---
        let mut user_rows = Vec::with_capacity(100);
        for i in 0..100 {
            user_rows.push(row!(User {
                name: format!("Seed User {i}"),
                email: format!("seed{i}@testbed.local"),
                email_verified_at: laravel::now(),
                password: "password",
            }));
        }
        let users = User::insert(user_rows).await?;
        console.success(&format!("seeded {users} users"));

        // Demo accounts for login testing.
        create!(User {
            name: "Admin",
            email: "admin@testbed.local",
            email_verified_at: laravel::now(),
            password: "password",
        })
        .await?;
        create!(User {
            name: "Simon",
            email: "simon@testbed.local",
            email_verified_at: laravel::now(),
            password: "password",
        })
        .await?;

        // --- Teams + pivots ---
        let mut team_rows = Vec::new();
        for i in 0..10 {
            team_rows.push(row!(Team {
                name: format!("Team {i}"),
                slug: format!("team-{i}"),
                owner_id: 1,
            }));
        }
        let teams = Team::insert(team_rows).await?;
        let mut pivot_rows = Vec::new();
        for team_id in 1..=10i64 {
            for user_id in 1..=5i64 {
                pivot_rows.push(row!(TeamUser {
                    team_id,
                    user_id,
                    role: "member",
                }));
            }
        }
        let pivots = TeamUser::insert(pivot_rows).await?;
        console.success(&format!("seeded {teams} teams, {pivots} memberships"));

        // --- Posts: 100k+ rows in chunks of 1000, messy by rotation ---
        let mut inserted = 0usize;
        let mut chunk: Vec<_> = Vec::with_capacity(1000);
        for i in 0..total_posts {
            let (title, body) = match i % 10 {
                0 => (
                    format!("🎉 Post {i} — emoji title 🚀 café ☕ ünïcödé"),
                    "Body with emoji 🎉 and ünïcödé text.".to_string(),
                ),
                1 => (
                    format!("منشور {i} — نص عربي من اليمين إلى اليسار"),
                    "هذا نص عربي للاختبار مع بعض English mixed in.".to_string(),
                ),
                2 => (format!("Long {}", "L".repeat(240)), "x".repeat(10_000)),
                3 => ("".to_string(), "".to_string()),
                4 => (
                    format!("Nulls {i}"),
                    "Body present, excerpt null, team null, published_at null.".to_string(),
                ),
                _ => (
                    format!("Post number {i} — the quick brown fox"),
                    format!("This is the body of post {i}. It has several sentences. Counting, numbers, and all that."),
                ),
            };
            let mut translations = TranslatableFields::default();
            if i % 7 == 0 {
                translations.set("title", "fr", format!("Article {i} — titre français"));
                translations.set("title", "de", format!("Beitrag {i} — deutscher Titel"));
            }
            chunk.push(row!(Post {
                user_id: (i % 100 + 1) as i64,
                team_id: if i % 4 == 0 { Some((i % 10 + 1) as i64) } else { None },
                title,
                slug: format!("seed-post-{i}"),
                body,
                status: if i % 3 == 0 { "draft" } else { "published" },
                translations,
            }));
            if chunk.len() == 1000 {
                inserted += Post::insert(std::mem::take(&mut chunk)).await? as usize;
                if inserted % 10_000 == 0 {
                    console.line(&format!("... {inserted} posts"));
                }
            }
        }
        if !chunk.is_empty() {
            inserted += Post::insert(chunk).await? as usize;
        }
        console.success(&format!("seeded {inserted} posts"));

        // Duplicate-key attempt: same slug twice; the second must fail.
        create!(Post {
            user_id: 1,
            title: "Duplicate slug",
            slug: "seed-duplicate",
            body: "first",
            status: "draft",
            translations: TranslatableFields::default(),
        })
        .await?;
        match create!(Post {
            user_id: 1,
            title: "Duplicate slug again",
            slug: "seed-duplicate",
            body: "second",
            status: "draft",
            translations: TranslatableFields::default(),
        })
        .await
        {
            Ok(_) => console.error("duplicate slug insert unexpectedly succeeded"),
            Err(e) => console.line(&format!("duplicate slug correctly rejected: {e}")),
        }

        // --- Comments (10k) ---
        let mut comment_rows = Vec::with_capacity(1000);
        let mut comments = 0usize;
        for i in 0..10_000 {
            comment_rows.push(row!(Comment {
                post_id: (i % 1000 + 1) as i64,
                user_id: (i % 100 + 1) as i64,
                body: if i % 50 == 0 {
                    "💬 تعليق مختلط mixed 🎉".to_string()
                } else {
                    format!("Comment {i}")
                },
            }));
            if comment_rows.len() == 1000 {
                comments += Comment::insert(std::mem::take(&mut comment_rows)).await? as usize;
            }
        }
        if !comment_rows.is_empty() {
            comments += Comment::insert(comment_rows).await? as usize;
        }
        console.success(&format!("seeded {comments} comments"));

        // --- Invoices, subscriptions, products ---
        let mut invoice_rows = Vec::new();
        invoice_rows.push(row!(Invoice {
            user_id: 101,
            number: "INV-ADMIN-00001".to_string(),
            amount_cents: 4_200,
            currency: "usd",
            status: "paid",
            stripe_invoice_id: None,
        }));
        for i in 0..500 {
            invoice_rows.push(row!(Invoice {
                user_id: (i % 100 + 1) as i64,
                number: format!("INV-2026-{i:05}"),
                amount_cents: 500 + (i * 137) % 99_000,
                currency: "usd",
                status: if i % 5 == 0 { "void" } else { "paid" },
                stripe_invoice_id: None,
            }));
        }
        let invoices = Invoice::insert(invoice_rows).await?;
        let mut sub_rows = Vec::new();
        for i in 0..50 {
            let start = laravel::now();
            let end = start.plus(30.days());
            sub_rows.push(row!(Subscription {
                user_id: (i % 100 + 1) as i64,
                stripe_subscription_id: None,
                price_id: if i % 2 == 0 { "price_monthly" } else { "price_yearly" },
                status: "active",
                current_period_start: start,
                current_period_end: end,
            }));
        }
        let subs = Subscription::insert(sub_rows).await?;
        let mut product_rows = Vec::new();
        for i in 0..20 {
            let mut t = TranslatableFields::default();
            t.set("name", "fr", format!("Produit {i}"));
            product_rows.push(row!(Product {
                name: format!("Product {i}"),
                translations: t,
                price_cents: 100 * (i + 1) as i64,
            }));
        }
        let products = Product::insert(product_rows).await?;
        console.success(&format!(
            "seeded {invoices} invoices, {subs} subscriptions, {products} products"
        ));

        // --- Malformed + huge fixture files ---
        let dir = std::path::Path::new("storage/app/fixtures");
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("corrupt.xlsx"), b"PK\x03\x04not a real xlsx at all")?;
        std::fs::write(dir.join("corrupt.ods"), b"this is not an ods file")?;
        std::fs::write(dir.join("corrupt.pdf"), b"%PDF-1.4 garbage \xff\xfe\x00")?;
        std::fs::write(dir.join("corrupt.png"), b"\x89PNG\r\n\x1a\nnot a png")?;
        std::fs::write(dir.join("empty.csv"), b"")?;
        let mut huge = std::fs::File::create(dir.join("huge.csv"))?;
        for i in 0..200_000 {
            writeln!(huge, "{i},user{i}@testbed.local,Name {i}")?;
        }
        console.success("wrote fixture files (corrupt xlsx/ods/pdf/png, empty csv, 200k-row csv)");

        console.success("testbed:seed done");
        Ok(())
    }
}

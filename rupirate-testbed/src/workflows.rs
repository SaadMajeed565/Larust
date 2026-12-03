use laravel::mail;
use laravel::queue::Queueable;
use laravel::time::ToSpan;
use laravel::workflow::{Run, workflow};

use crate::mail::WelcomeMail;
use crate::models::User;

/// Onboard a new user: welcome email now, tips email after 3 days if they
/// have not created a post yet.
#[derive(Queueable)]
pub struct OnboardUser {
    pub user_id: i64,
}

#[workflow(name = "testbed.onboard-user")]
impl OnboardUser {
    async fn handle(self, run: &Run) -> laravel::Result<()> {
        run.step("send welcome email", self.send_welcome_email()).await?;

        run.sleep(3.days()).await?;

        if run.step("count posts", self.count_posts()).await? == 0 {
            run.step("send tips", self.send_tips()).await?;
        }

        Ok(())
    }

    async fn send_welcome_email(&self) -> laravel::Result<()> {
        let user = User::find_or_fail(self.user_id).await?;
        mail::to(&user.email)
            .send(WelcomeMail {
                name: user.name.clone(),
            })
            .await?;
        Ok(())
    }

    async fn count_posts(&self) -> laravel::Result<i64> {
        Ok(crate::models::Post::query()
            .filter(crate::models::Post::user_id.eq(self.user_id))
            .count()
            .await? as i64)
    }

    async fn send_tips(&self) -> laravel::Result<()> {
        let user = User::find_or_fail(self.user_id).await?;
        mail::to(&user.email)
            .send(WelcomeMail {
                name: format!("{} — here are some tips to get started", user.name),
            })
            .await?;
        Ok(())
    }
}

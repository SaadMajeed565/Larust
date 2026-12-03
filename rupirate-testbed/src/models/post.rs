use laravel::model::{BelongsTo, HasMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use rupirate_scout::Searchable;
use rupirate_tags::HasTags;
use rupirate_translatable::{HasTranslations, TranslatableFields};
use serde_json::{Map, Value as Json};

use crate::models::{Comment, Team, User};

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub team_id: Option<i64>,
    pub title: String,
    pub slug: String,
    pub body: String,
    pub excerpt: Option<String>,
    pub status: String,
    pub published_at: Option<Timestamp>,
    pub translations: TranslatableFields,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub team: BelongsTo<Option<Team>>,
    #[has_many]
    pub comments: HasMany<Comment>,
}

impl HasTranslations for Post {
    fn translatable(&self) -> &TranslatableFields {
        &self.translations
    }

    fn translatable_mut(&mut self) -> &mut TranslatableFields {
        &mut self.translations
    }
}

impl HasTags for Post {
    fn taggable_type(&self) -> &'static str {
        "posts"
    }

    fn taggable_id(&self) -> i64 {
        self.id
    }
}

impl Searchable for Post {
    fn searchable_key(&self) -> Json {
        Json::from(self.id)
    }

    fn to_searchable_array(&self) -> Map<String, Json> {
        let mut map = Map::new();
        map.insert("id".to_string(), Json::from(self.id));
        map.insert("title".to_string(), Json::from(self.title.clone()));
        map.insert("body".to_string(), Json::from(self.body.clone()));
        map.insert("slug".to_string(), Json::from(self.slug.clone()));
        map
    }
}

#[factory(Post)]
pub struct PostFactory;

impl PostFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Post> {
        create!(Post {
            user: User::factory(),
            title: fake.sentence(),
            slug: fake.unique().slug(),
            body: fake.paragraph(),
            excerpt: None,
            status: "published",
            published_at: laravel::now(),
            translations: TranslatableFields::default(),
        })
    }
}

use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use rupirate_translatable::{HasTranslations, TranslatableFields};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub translations: TranslatableFields,
    pub price_cents: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl HasTranslations for Product {
    fn translatable(&self) -> &TranslatableFields {
        &self.translations
    }

    fn translatable_mut(&mut self) -> &mut TranslatableFields {
        &mut self.translations
    }
}

#[factory(Product)]
pub struct ProductFactory;

impl ProductFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Product> {
        create!(Product {
            name: fake.words(2),
            translations: TranslatableFields::default(),
            price_cents: fake.number(100..=99900),
        })
    }
}

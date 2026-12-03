use laravel::Application;
use rupirate_data::{Data, DataCollection, DataConfig, DataService, Rule, Rules, Transform};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct UserData {
    name: String,
    email: String,
    age: Option<u8>,
    role: String,
}

impl Data for UserData {
    fn rules() -> Rules {
        Rules::new()
            .field("name", [Rule::Required, Rule::MinLength(2)])
            .field("email", [Rule::Required, Rule::Email])
            .field("age", [Rule::Nullable, Rule::Min(0.0), Rule::Max(150.0)])
            .field("role", [Rule::In(vec!["admin".into(), "user".into()])])
    }
}

fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(rupirate_data::DataServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn service_is_registered(app: Application) {
    let service = app.resolve::<DataService>().await;
    assert!(!service.config().validate_on_decode);
}

#[laravel::test(app = create)]
async fn service_decodes_and_validates(app: Application) {
    let service = app.resolve::<DataService>().await;
    let user: UserData = service
        .decode_json(r#"{"name": "Simon", "email": "simon@incorp.example", "role": "user"}"#)
        .unwrap();
    assert_eq!(user.name, "Simon");
    assert_eq!(user.age, None);
    // validate_on_decode is off by default, so a bad object still decodes here...
    let bad: UserData = service
        .decode_json(r#"{"name": "S", "email": "nope", "role": "root"}"#)
        .unwrap();
    // ...but the object itself knows it's invalid.
    assert!(bad.validate().is_err());
    // And the service validates raw values directly.
    assert!(service
        .validate(&json!({"name": "Simon"}), &UserData::rules())
        .is_err());
}

#[test]
fn dto_round_trips_through_json() {
    let user = UserData {
        name: "Simon".into(),
        email: "simon@incorp.example".into(),
        age: Some(30),
        role: "user".into(),
    };
    let json = user.to_json().unwrap();
    let decoded = UserData::from_json(&json).unwrap();
    assert_eq!(decoded, user);
    assert_eq!(user.to_value()["email"], "simon@incorp.example");
    assert!(user.validate().is_ok());
}

#[test]
fn dto_validation_reports_every_bad_field() {
    let user = UserData {
        name: "S".into(),
        email: "nope".into(),
        age: Some(200),
        role: "root".into(),
    };
    let errors = user.validate().unwrap_err();
    assert_eq!(errors.messages().len(), 4);
    assert_eq!(
        errors.first("email"),
        Some("The email field must be a valid email address.")
    );
}

#[test]
fn collection_validates_with_indexed_errors() {
    let users = DataCollection::from_vec(vec![
        UserData {
            name: "Simon".into(),
            email: "simon@incorp.example".into(),
            age: None,
            role: "user".into(),
        },
        UserData {
            name: "X".into(),
            email: "bad".into(),
            age: None,
            role: "user".into(),
        },
    ]);
    assert_eq!(users.len(), 2);
    let errors = users.validate_all().unwrap_err();
    assert!(errors.get("items.1.name").is_some());
    assert!(errors.get("items.1.email").is_some());
    assert!(errors.get("items.0.name").is_none());
    let names = users.map(|user| user.name.clone());
    assert_eq!(names, vec!["Simon", "X"]);
    let json = users.to_json().unwrap();
    assert_eq!(
        DataCollection::<UserData>::from_json(&json).unwrap().len(),
        2
    );
}

#[test]
fn transform_hides_internal_fields() {
    let user = UserData {
        name: "Simon".into(),
        email: "simon@incorp.example".into(),
        age: Some(30),
        role: "admin".into(),
    };
    let public = Transform::new().only(["name", "email"]).apply_to(&user);
    assert_eq!(
        public,
        json!({"name": "Simon", "email": "simon@incorp.example"})
    );
}

#[test]
fn strict_service_rejects_invalid_objects() {
    let service = DataService::new(DataConfig {
        validate_on_decode: true,
    });
    let result: Result<UserData, _> =
        service.decode_json(r#"{"name": "S", "email": "nope", "role": "user"}"#);
    assert!(matches!(
        result,
        Err(rupirate_data::DataError::Validation(_))
    ));
    let ok: UserData = service
        .decode_json(r#"{"name": "Simon", "email": "simon@incorp.example", "role": "user"}"#)
        .unwrap();
    assert_eq!(ok.name, "Simon");
}

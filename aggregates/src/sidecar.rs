//! Who follows the api's events, and which.

use evento::{Aggregate, AggregateEvent};

use crate::aisles::Aisles;
use crate::contact::ContactMessage;
use crate::groceries::Groceries;
use crate::identity::{
    AccountInvitation, EmailAdded, EmailRegistered, PasswordChanged, Session, User,
};
use crate::image::Image;
use crate::ingredients::IngredientNames;
use crate::list::List;
use crate::plat::Plat;
use crate::recipe::Recipe;
use crate::recipe_import::RecipeImport;
use crate::settings::Settings;
use crate::suspension::Suspension;
use crate::tutorial::Tutorial;

/// One of the applications that build read models of their own from the
/// api's events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sidecar {
    /// The public and landing pages.
    Www,
    /// The administration.
    Admin,
    /// The application in a browser.
    App,
}

impl Sidecar {
    pub const ALL: [Sidecar; 3] = [Sidecar::Www, Sidecar::Admin, Sidecar::App];

    /// The name it goes by in the api's configuration and logs.
    pub fn name(self) -> &'static str {
        match self {
            Sidecar::Www => "www",
            Sidecar::Admin => "admin",
            Sidecar::App => "app",
        }
    }

    /// The aggregate types it reads. Whatever is not listed stays in the
    /// api: an aggregate is added here when a read model needs it.
    ///
    /// The indexes and the mailed codes of the identity (`EmailAccount`,
    /// `OAuth2Account`, `PasskeyCredential`, `EmailChallenge`) are on no
    /// list: they are what signing in is checked against, and only the api
    /// signs anyone in.
    pub fn reads(self) -> Vec<&'static str> {
        match self {
            // Nothing of a user is public: of the recipes www keeps and
            // shows how many there are, and nothing they say.
            Sidecar::Www => vec![Recipe::aggregate_type()],
            // The users, with their sessions and the invitations (what
            // `timada_identity::read_model_subscription` follows) and who
            // among them is suspended, and what the people who run
            // imkitchen look after: the recipes, how their imports went,
            // their pictures, the messages written to imkitchen and the
            // names of ingredients said to be the same.
            Sidecar::Admin => vec![
                User::aggregate_type(),
                Session::aggregate_type(),
                AccountInvitation::aggregate_type(),
                Suspension::aggregate_type(),
                Recipe::aggregate_type(),
                RecipeImport::aggregate_type(),
                Image::aggregate_type(),
                ContactMessage::aggregate_type(),
                IngredientNames::aggregate_type(),
            ],
            // What a user reads in app: their recipes, the plats they
            // compose of them, their list, what they say of its groceries,
            // the aisles they sort them into, the names of ingredients
            // said to be the same, which their groceries merge by, their
            // settings and how far they are through the tutorial. And who reads it: the
            // sessions, and the users they sign in, less their passwords
            // ([`Sidecar::told`]).
            Sidecar::App => vec![
                User::aggregate_type(),
                Session::aggregate_type(),
                Recipe::aggregate_type(),
                Plat::aggregate_type(),
                List::aggregate_type(),
                Groceries::aggregate_type(),
                Aisles::aggregate_type(),
                IngredientNames::aggregate_type(),
                Settings::aggregate_type(),
                Tutorial::aggregate_type(),
            ],
        }
    }

    /// `event` as it is told: what it reads, less what it has no use for
    /// and is not to hold.
    ///
    /// app shows of a user their address and their name, and signs nobody
    /// in: the events of a user reach it with the hash of their password
    /// emptied. admin is told them whole, as the api keeps them.
    pub fn told(self, mut event: evento::Event) -> evento::Event {
        if self != Sidecar::App || event.aggregate_type != User::aggregate_type() {
            return event;
        }
        let name = event.name.as_str();
        let told = if name == EmailRegistered::event_name() {
            bitcode::decode::<EmailRegistered>(&event.data).map(|registered| {
                bitcode::encode(&EmailRegistered {
                    password_hash: String::new(),
                    ..registered
                })
            })
        } else if name == EmailAdded::event_name() {
            bitcode::decode::<EmailAdded>(&event.data).map(|added| {
                bitcode::encode(&EmailAdded {
                    password_hash: String::new(),
                    ..added
                })
            })
        } else if name == PasswordChanged::event_name() {
            Ok(bitcode::encode(&PasswordChanged {
                password_hash: String::new(),
            }))
        } else {
            return event;
        };
        // One that does not read as what it is named says nothing at all,
        // rather than what it was not to say.
        event.data = told.unwrap_or_default();
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event<E: AggregateEvent + bitcode::Encode>(data: &E) -> evento::Event {
        evento::Event {
            id: Default::default(),
            aggregate_id: "alice".to_owned(),
            aggregate_type: E::aggregate_type().to_owned(),
            version: 1,
            name: E::event_name().to_owned(),
            routing_key: None,
            tenant: String::new(),
            data: bitcode::encode(data),
            metadata: Default::default(),
            timestamp: 0,
            timestamp_subsec: 0,
        }
    }

    #[test]
    fn app_is_told_of_a_user_without_the_hash_of_their_password() {
        let registered = event(&EmailRegistered {
            email: "alice@example.com".to_owned(),
            label: "Alice".to_owned(),
            password_hash: "$argon2id$secret".to_owned(),
        });
        let told = Sidecar::App.told(registered.clone());
        let said: EmailRegistered = bitcode::decode(&told.data).unwrap();
        assert_eq!(
            (
                said.email.as_str(),
                said.label.as_str(),
                said.password_hash.as_str()
            ),
            ("alice@example.com", "Alice", "")
        );

        let added = Sidecar::App.told(event(&EmailAdded {
            email: "alice@example.com".to_owned(),
            password_hash: "$argon2id$secret".to_owned(),
        }));
        let said: EmailAdded = bitcode::decode(&added.data).unwrap();
        assert_eq!(
            (said.email.as_str(), said.password_hash.as_str()),
            ("alice@example.com", "")
        );

        let changed = Sidecar::App.told(event(&PasswordChanged {
            password_hash: "$argon2id$secret".to_owned(),
        }));
        let said: PasswordChanged = bitcode::decode(&changed.data).unwrap();
        assert_eq!(said.password_hash, "");

        // admin is told them as they are, and app the others.
        assert_eq!(Sidecar::Admin.told(registered.clone()), registered);
        let started = event(&crate::identity::Started {
            user_id: "alice".to_owned(),
            expires_at: 1,
            user_agent: None,
            ip: None,
        });
        assert_eq!(Sidecar::App.told(started.clone()), started);
    }
}

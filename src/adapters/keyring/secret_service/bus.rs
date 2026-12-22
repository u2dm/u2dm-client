use std::collections::HashMap;
use std::env;
use std::io::ErrorKind;
use std::time::Duration;

use futures_util::stream::{self, BoxStream};
use futures_util::{StreamExt, future};
use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::connection::Builder;
use zbus::message::Type;
use zbus::names::OwnedUniqueName;
use zbus::zvariant::{
    DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Type as Signature, Value,
};
use zbus::{Connection, Error, MatchRule, MessageStream, Result};

use crate::domain::keyring::KeyringService;

pub(super) const SERVICE: &str = "org.freedesktop.secrets";
pub(super) const KDE_WALLET: [&str; 3] = [
    "org.kde.secretservicecompat",
    "org.kde.kwalletd6",
    "org.kde.kwalletd5",
];
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";
const COLLECTION_INTERFACE: &str = "org.freedesktop.Secret.Collection";
const COLLECTION_LABEL: &str = "org.freedesktop.Secret.Collection.Label";
const PROMPT_INTERFACE: &str = "org.freedesktop.Secret.Prompt";
const PROMPT_COMPLETED: &str = "Completed";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const NAME_OWNER_CHANGED: &str = "NameOwnerChanged";
const DEFAULT_ALIAS: &str = "default";
const NO_OBJECT: &str = "/";
const NO_PARENT_WINDOW: &str = "";
const ANSWER_WAIT: Duration = Duration::from_secs(25);
const QUEUED_SIGNALS: usize = 64;
const CURRENT_DESKTOP_ENV: &str = "XDG_CURRENT_DESKTOP";
const KDE: &str = "KDE";
const NOT_RUNNING: [&str; 4] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.Spawn.",
    "org.freedesktop.systemd1.",
];
const UNKNOWN_OBJECT: &str = "org.freedesktop.DBus.Error.UnknownObject";
const GONE: [&str; 3] = [
    UNKNOWN_OBJECT,
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.Secret.Error.NoSuchObject",
];
const SERVICES: [(&str, KeyringService); 5] = [
    ("org.kde.ksecretd", KeyringService::KdeWallet),
    ("org.kde.kwalletd6", KeyringService::KdeWallet),
    ("org.kde.kwalletd5", KeyringService::KdeWallet),
    ("org.gnome.keyring", KeyringService::GnomeKeyring),
    (
        "org.keepassxc.KeePassXC.MainWindow",
        KeyringService::KeePassXc,
    ),
];

pub(super) type Attributes<'a> = HashMap<&'a str, &'a str>;

pub(super) struct FoundItems {
    pub(super) unlocked: Vec<OwnedObjectPath>,
    pub(super) locked: Vec<OwnedObjectPath>,
}

pub(super) struct Prompt {
    path: OwnedObjectPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PromptEnd {
    Accepted,
    Dismissed,
    Unanswered,
    ServiceGone,
    Failed,
}

pub(super) struct Bus {
    connection: Connection,
}

impl Bus {
    pub(super) async fn connect() -> Result<Self> {
        let connection = Builder::session()?
            .method_timeout(ANSWER_WAIT)
            .build()
            .await?;
        Ok(Self { connection })
    }

    pub(super) fn connection(&self) -> Connection {
        self.connection.clone()
    }

    pub(super) async fn changes(&self) -> Result<BoxStream<'static, ()>> {
        let contents = MatchRule::builder()
            .msg_type(Type::Signal)
            .path_namespace(SERVICE_PATH)?
            .build();
        let changes = stream::select(self.owner_changes().await?, self.signals(contents).await?);
        Ok(changes
            .filter_map(|signal| future::ready(signal.ok().map(drop)))
            .boxed())
    }

    async fn signals(&self, rule: MatchRule<'_>) -> Result<MessageStream> {
        MessageStream::for_match_rule(rule, &self.connection, Some(QUEUED_SIGNALS)).await
    }

    pub(super) async fn owner(&self) -> Result<OwnedUniqueName> {
        self.owner_of(SERVICE).await
    }

    async fn owner_of(&self, name: &str) -> Result<OwnedUniqueName> {
        self.ask_bus("GetNameOwner", &(name,)).await
    }

    async fn ask_bus<A, R>(&self, method: &str, arguments: &A) -> Result<R>
    where
        A: Serialize + DynamicType + Sync,
        R: DeserializeOwned + Signature,
    {
        self.connection
            .call_method(Some(BUS), BUS_PATH, Some(BUS), method, arguments)
            .await?
            .body()
            .deserialize()
    }

    async fn ask_service<A, R>(&self, method: &str, arguments: &A) -> Result<R>
    where
        A: Serialize + DynamicType + Sync,
        R: DeserializeOwned + Signature,
    {
        self.connection
            .call_method(
                Some(SERVICE),
                SERVICE_PATH,
                Some(SERVICE_INTERFACE),
                method,
                arguments,
            )
            .await?
            .body()
            .deserialize()
    }

    async fn property<T>(&self, path: &ObjectPath<'_>, interface: &str, name: &str) -> Result<T>
    where
        T: TryFrom<OwnedValue>,
        T::Error: Into<Error>,
    {
        let value: OwnedValue = self
            .connection
            .call_method(
                Some(SERVICE),
                path,
                Some(PROPERTIES_INTERFACE),
                "Get",
                &(interface, name),
            )
            .await?
            .body()
            .deserialize()?;
        T::try_from(value).map_err(Into::into)
    }

    pub(super) async fn service(&self) -> Option<KeyringService> {
        let owner = self.owner().await.ok()?;
        for (name, service) in SERVICES {
            if self.owner_of(name).await.is_ok_and(|other| other == owner) {
                return Some(service);
            }
        }
        None
    }

    pub(super) async fn collections(&self) -> Result<Vec<OwnedObjectPath>> {
        let service = ObjectPath::try_from(SERVICE_PATH)?;
        self.property(&service, SERVICE_INTERFACE, "Collections")
            .await
    }

    pub(super) async fn start(&self, name: &str) -> bool {
        let started: Result<u32> = self.ask_bus("StartServiceByName", &(name, 0_u32)).await;
        match started {
            Ok(_) => {
                tracing::info!(name, "no keyring was running, so one was started");
                true
            }
            Err(e) => {
                tracing::debug!(name, "this keyring cannot be started: {e}");
                false
            }
        }
    }

    pub(super) async fn is_locked(&self, collection: &ObjectPath<'_>) -> Result<bool> {
        self.property(collection, COLLECTION_INTERFACE, "Locked")
            .await
    }

    pub(super) async fn label(&self, collection: &ObjectPath<'_>) -> Result<String> {
        self.property(collection, COLLECTION_INTERFACE, "Label")
            .await
    }

    pub(super) async fn lists_items(&self, collection: &ObjectPath<'_>) -> Result<bool> {
        let items: Vec<OwnedObjectPath> = self
            .property(collection, COLLECTION_INTERFACE, "Items")
            .await?;
        Ok(!items.is_empty())
    }

    pub(super) async fn default_collection(&self) -> Result<Option<OwnedObjectPath>> {
        let path: OwnedObjectPath = self.ask_service("ReadAlias", &(DEFAULT_ALIAS,)).await?;
        Ok(existing(path))
    }

    pub(super) async fn search(&self, attributes: &Attributes<'_>) -> Result<FoundItems> {
        let (unlocked, locked) = self.ask_service("SearchItems", &(attributes,)).await?;
        Ok(FoundItems { unlocked, locked })
    }

    pub(super) async fn unlock(&self, objects: &[OwnedObjectPath]) -> Result<Option<Prompt>> {
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
            self.ask_service("Unlock", &(objects,)).await?;
        Ok(existing(prompt).map(|path| Prompt { path }))
    }

    pub(super) async fn create_default(&self, label: &str) -> Result<Option<Prompt>> {
        let properties = HashMap::from([(COLLECTION_LABEL, Value::from(label))]);
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = self
            .ask_service("CreateCollection", &(properties, DEFAULT_ALIAS))
            .await?;
        Ok(existing(prompt).map(|path| Prompt { path }))
    }

    pub(super) async fn run_prompt(&self, prompt: &Prompt) -> Result<PromptEnd> {
        let answered = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(PROMPT_INTERFACE)?
            .member(PROMPT_COMPLETED)?
            .path(prompt.path.as_ref())?
            .build();
        let mut answers = self.signals(answered).await?;
        let mut owner_changes = self.owner_changes().await?;
        self.connection
            .call_method(
                Some(SERVICE),
                &prompt.path,
                Some(PROMPT_INTERFACE),
                "Prompt",
                &(NO_PARENT_WINDOW,),
            )
            .await?;
        tokio::select! {
            answer = answers.next() => {
                let Some(answer) = answer else { return Ok(PromptEnd::ServiceGone) };
                let (dismissed, _): (bool, OwnedValue) = answer?.body().deserialize()?;
                Ok(if dismissed { PromptEnd::Dismissed } else { PromptEnd::Accepted })
            }
            _ = owner_changes.next() => Ok(PromptEnd::ServiceGone),
        }
    }

    async fn owner_changes(&self) -> Result<MessageStream> {
        let owner = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BUS)?
            .interface(BUS)?
            .member(NAME_OWNER_CHANGED)?
            .add_arg(SERVICE)?
            .build();
        self.signals(owner).await
    }
}

pub(super) fn is_kde_session() -> bool {
    env::var(CURRENT_DESKTOP_ENV)
        .is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == KDE))
}

fn existing(path: OwnedObjectPath) -> Option<OwnedObjectPath> {
    (path.as_str() != NO_OBJECT).then_some(path)
}

pub(super) fn is_not_running(error: &Error) -> bool {
    match error {
        Error::MethodError(name, ..) => NOT_RUNNING
            .iter()
            .any(|prefix| name.as_str().starts_with(prefix)),
        Error::Address(_) => true,
        Error::Connection(e, _) | Error::InputOutput(e) => {
            matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused)
        }
        _ => false,
    }
}

pub(super) fn is_starting_or_stopping(error: &Error) -> bool {
    matches!(error, Error::MethodError(name, ..) if name.as_str() == UNKNOWN_OBJECT)
}

pub(super) fn is_gone(error: &Error) -> bool {
    matches!(error, Error::MethodError(name, ..) if GONE.contains(&name.as_str()))
}

pub(super) fn lost_the_bus(error: &Error) -> bool {
    matches!(error, Error::InputOutput(e) if e.kind() != ErrorKind::TimedOut)
}

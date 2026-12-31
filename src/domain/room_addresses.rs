use std::iter;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomAddresses {
    main: Option<String>,
    others: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressChange {
    Add(String),
    Publish(String),
    MakeMain(String),
    Remove(String),
}

impl AddressChange {
    pub fn alias(&self) -> &str {
        match self {
            Self::Add(alias)
            | Self::Publish(alias)
            | Self::MakeMain(alias)
            | Self::Remove(alias) => alias,
        }
    }
}

impl RoomAddresses {
    pub fn new(main: Option<String>, others: impl IntoIterator<Item = String>) -> Self {
        let mut addresses = Self {
            main,
            others: Vec::new(),
        };
        for alias in others {
            if !addresses.publishes(&alias) {
                addresses.others.push(alias);
            }
        }
        addresses
    }

    pub fn main(&self) -> Option<&str> {
        self.main.as_deref()
    }

    pub fn others(&self) -> &[String] {
        &self.others
    }

    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.main.iter().chain(&self.others).map(String::as_str)
    }

    pub fn publishes(&self, alias: &str) -> bool {
        self.all().any(|published| published == alias)
    }

    pub fn after(&self, change: &AddressChange) -> Self {
        let without = |alias: &str| {
            self.others
                .iter()
                .filter(move |other| *other != alias)
                .cloned()
                .collect::<Vec<_>>()
        };
        match change {
            AddressChange::Add(alias) | AddressChange::Publish(alias) if self.main.is_some() => {
                Self::new(
                    self.main.clone(),
                    self.others.iter().cloned().chain(iter::once(alias.clone())),
                )
            }
            AddressChange::Add(alias)
            | AddressChange::Publish(alias)
            | AddressChange::MakeMain(alias) => Self::new(
                Some(alias.clone()),
                self.main.iter().cloned().chain(without(alias)),
            ),
            AddressChange::Remove(alias) => Self::new(
                self.main.clone().filter(|main| main != alias),
                without(alias),
            ),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerAddresses {
    pub local: Vec<String>,
    pub listed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressFailure {
    Taken,
    Unusable,
    Refused,
    Failed,
}

pub type AddressResult = Result<(), AddressFailure>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListingFailure {
    Refused,
    Failed,
}

pub type ListingResult = Result<(), ListingFailure>;

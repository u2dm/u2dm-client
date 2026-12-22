use std::io::Result as IoResult;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::{env, fs, thread};

use tokio::task::spawn_blocking;
use xdg::BaseDirectories;

use crate::domain::keyring::KeyringService;
use crate::locale::{LocaleRequest, MESSAGE_LOCALE_KEYS};

const KWALLET_MANAGER: &str = "org.kde.kwalletmanager";
const KWALLET_MANAGER_5: &str = "org.kde.kwalletmanager5";
const KEEP_SECRET: &str = "org.kde.keepsecret";
const SEAHORSE: &str = "org.gnome.seahorse.Application";
const KEEPASSXC: &str = "org.keepassxc.KeePassXC";
const APPLICATIONS_DIR: &str = "applications";
const ENTRY_GROUP: &str = "[Desktop Entry]";
const NAME: &str = "Name";
const EXEC: &str = "Exec";
const HIDDEN: &str = "Hidden";
const PATH_ENV: &str = "PATH";
const FIELD_CODE: char = '%';
const REAPER: &str = "keyring-manager";

#[derive(Debug)]
pub(super) struct Manager {
    pub(super) name: String,
    program: String,
    arguments: Vec<String>,
}

impl Manager {
    pub(super) async fn installed_for(service: Option<KeyringService>) -> Option<Self> {
        spawn_blocking(move || candidates(service).iter().find_map(|id| Self::read(id)))
            .await
            .ok()
            .flatten()
    }

    fn read(id: &str) -> Option<Self> {
        let file = Path::new(APPLICATIONS_DIR).join(format!("{id}.desktop"));
        let entry = fs::read_to_string(BaseDirectories::new().find_data_file(file)?).ok()?;
        Self::parse(&entry, &names_wanted())
    }

    fn parse(entry: &str, names: &[String]) -> Option<Self> {
        let value = |wanted: &str| value_of(entry, wanted);
        if value(HIDDEN).as_deref() == Some("true") {
            return None;
        }
        let mut command = arguments_of(&value(EXEC)?).into_iter();
        let program = command.next().filter(|program| is_installed(program))?;
        Some(Self {
            name: names.iter().find_map(|name| value(name))?,
            program,
            arguments: command.collect(),
        })
    }

    pub(super) fn launch(&self) -> IoResult<()> {
        let mut process = Command::new(&self.program)
            .args(&self.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        thread::Builder::new()
            .name(REAPER.to_owned())
            .spawn(move || drop(process.wait()))?;
        Ok(())
    }
}

const fn candidates(service: Option<KeyringService>) -> &'static [&'static str] {
    match service {
        Some(KeyringService::KdeWallet) => &[KWALLET_MANAGER, KWALLET_MANAGER_5, KEEP_SECRET],
        Some(KeyringService::KeePassXc) => &[KEEPASSXC],
        Some(KeyringService::GnomeKeyring) | None => &[SEAHORSE, KEEP_SECRET],
    }
}

fn names_wanted() -> Vec<String> {
    LocaleRequest::from_env(MESSAGE_LOCALE_KEYS)
        .map_or_else(Vec::new, |locale| locale.candidates())
        .into_iter()
        .map(|locale| format!("{NAME}[{locale}]"))
        .chain([NAME.to_owned()])
        .collect()
}

fn value_of(entry: &str, wanted: &str) -> Option<String> {
    entry
        .lines()
        .skip_while(|line| line.trim_end() != ENTRY_GROUP)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim_end() == wanted)
        .map(|(_, value)| unescaped(value.trim()))
}

fn unescaped(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            plain.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => plain.push(' '),
            Some('n') => plain.push('\n'),
            Some('t') => plain.push('\t'),
            Some('r') => plain.push('\r'),
            Some('\\') | None => plain.push('\\'),
            Some(other) => plain.extend(['\\', other]),
        }
    }
    plain
}

fn arguments_of(exec: &str) -> Vec<String> {
    split_quoted(exec)
        .into_iter()
        .filter(|argument| !is_field_code(argument))
        .map(|argument| argument.replace("%%", "%"))
        .collect()
}

fn split_quoted(exec: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut argument: Option<String> = None;
    let mut quoted = false;
    let mut characters = exec.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => {
                quoted = !quoted;
                argument.get_or_insert_default();
            }
            '\\' if quoted => argument.get_or_insert_default().extend(characters.next()),
            ' ' | '\t' if !quoted => arguments.extend(argument.take()),
            other => argument.get_or_insert_default().push(other),
        }
    }
    arguments.extend(argument);
    arguments
}

fn is_field_code(argument: &str) -> bool {
    argument
        .strip_prefix(FIELD_CODE)
        .is_some_and(|code| code.len() == 1 && !code.starts_with(FIELD_CODE))
}

fn is_installed(program: &str) -> bool {
    let program = Path::new(program);
    if program.is_absolute() {
        return program.is_file();
    }
    env::var_os(PATH_ENV)
        .is_some_and(|dirs| env::split_paths(&dirs).any(|dir| dir.join(program).is_file()))
}

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs};

use ashpd::desktop::ResponseError;
use ashpd::desktop::background::{Background, BackgroundProxy, BackgroundRequestOptions};
use ashpd::{AppID, PortalError, is_sandboxed, register_host_app_with_connection};
use async_trait::async_trait;
use tokio::fs::remove_file;
use tokio::time::timeout;
use zbus::Connection;

use crate::config::{APP_ID, START_IN_BACKGROUND};
use crate::ports::background::{
    BackgroundGrant, BackgroundPort, BackgroundRefusal, BackgroundRule,
};

const HOST_WAIT: Duration = Duration::from_secs(10);
const DIALOG_WAIT: Duration = Duration::from_mins(5);
const REPLACED_WHILE_RUNNING: &str = " (deleted)";
const EXEC_RESERVED: &[char] = &[
    ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')',
    '`',
];
const EXEC_ESCAPED: &[char] = &['"', '`', '$', '\\'];
const SWITCHED_OFF: [(&str, &str); 2] =
    [("Hidden", "true"), ("X-GNOME-Autostart-enabled", "false")];

pub(super) struct PortalBackground {
    autostart_entry: PathBuf,
    sandboxed: bool,
}

impl PortalBackground {
    pub(super) fn new(autostart_entry: PathBuf) -> Self {
        Self {
            autostart_entry,
            sandboxed: is_sandboxed(),
        }
    }

    async fn ask(&self, start_at_login: bool) -> Result<BackgroundGrant, BackgroundRefusal> {
        let options = self.options(start_at_login)?;
        let connection = Connection::session().await.map_err(|e| {
            tracing::warn!("no session bus, so no background portal: {e}");
            BackgroundRefusal::NoPortal
        })?;
        register(connection.clone()).await?;
        let answer = respond(connection, options).await.map_err(|e| {
            tracing::warn!("the background portal granted nothing: {e}");
            refusal_of(e, BackgroundRefusal::Failed)
        })?;
        Ok(BackgroundGrant {
            runs: answer.run_in_background(),
            starts_at_login: answer.auto_start(),
        })
    }

    fn options(&self, start_at_login: bool) -> Result<BackgroundRequestOptions, BackgroundRefusal> {
        let options = BackgroundRequestOptions::default().set_auto_start(start_at_login);
        if !start_at_login {
            return Ok(options);
        }
        Ok(options.set_command(self.command_line()?))
    }

    fn command_line(&self) -> Result<Vec<String>, BackgroundRefusal> {
        let program = env::current_exe()
            .ok()
            .and_then(|path| path.into_os_string().into_string().ok())
            .ok_or_else(|| {
                tracing::warn!("this program's path is unknown, so it cannot start at login");
                BackgroundRefusal::Failed
            })?;
        let program = program
            .strip_suffix(REPLACED_WHILE_RUNNING)
            .unwrap_or(&program);
        let program = if self.sandboxed {
            program.to_owned()
        } else {
            quoted_for_exec(program)
        };
        Ok(vec![program, START_IN_BACKGROUND.to_owned()])
    }

    async fn stop_starting_at_login(&self) -> Result<BackgroundGrant, BackgroundRefusal> {
        match remove_file(&self.autostart_entry).await {
            Ok(()) => tracing::info!("removed the autostart entry without the portal"),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!("the autostart entry could not be removed: {e}");
                return Err(BackgroundRefusal::Failed);
            }
        }
        Ok(BackgroundGrant {
            runs: true,
            starts_at_login: false,
        })
    }
}

#[async_trait]
impl BackgroundPort for PortalBackground {
    fn rule(&self) -> BackgroundRule {
        if self.sandboxed {
            BackgroundRule::NeedsPermission
        } else {
            BackgroundRule::Free
        }
    }

    fn starts_at_login(&self) -> Option<bool> {
        if self.sandboxed {
            return None;
        }
        let entry = fs::read_to_string(&self.autostart_entry);
        Some(entry.is_ok_and(|entry| is_switched_on(&entry)))
    }

    async fn request(&self, start_at_login: bool) -> Result<BackgroundGrant, BackgroundRefusal> {
        let wait = if self.sandboxed {
            DIALOG_WAIT
        } else {
            HOST_WAIT
        };
        let answer = timeout(wait, self.ask(start_at_login))
            .await
            .unwrap_or_else(|_| {
                tracing::warn!("the background portal did not answer in time");
                Err(BackgroundRefusal::Failed)
            });
        tracing::info!(
            start_at_login,
            ?answer,
            "asked the desktop to run in the background"
        );
        if answer.is_err() && !start_at_login && !self.sandboxed {
            return self.stop_starting_at_login().await;
        }
        answer
    }
}

async fn register(connection: Connection) -> Result<(), BackgroundRefusal> {
    let registered = async {
        let app = AppID::try_from(APP_ID)?;
        register_host_app_with_connection(connection, app).await
    };
    registered.await.map_err(|e| {
        tracing::warn!("the desktop portal did not register {APP_ID}: {e}");
        refusal_of(e, BackgroundRefusal::NotInstalled)
    })
}

async fn respond(
    connection: Connection,
    options: BackgroundRequestOptions,
) -> ashpd::Result<Background> {
    let portal = BackgroundProxy::with_connection(connection).await?;
    portal.request_background(None, options).await?.response()
}

fn refusal_of(error: ashpd::Error, refused_by_portal: BackgroundRefusal) -> BackgroundRefusal {
    let said = match error {
        ashpd::Error::Response(ResponseError::Cancelled) => return BackgroundRefusal::Denied,
        ashpd::Error::Response(ResponseError::Other) => return BackgroundRefusal::Failed,
        ashpd::Error::Portal(said) => said,
        ashpd::Error::Zbus(error) => PortalError::from(error),
        _ => return BackgroundRefusal::NoPortal,
    };
    if matches!(said, PortalError::ZBus(_)) {
        BackgroundRefusal::NoPortal
    } else {
        refused_by_portal
    }
}

fn quoted_for_exec(program: &str) -> String {
    let program = program.replace('%', "%%");
    if !program.contains(EXEC_RESERVED) {
        return program;
    }
    let mut quoted = String::from('"');
    for character in program.chars() {
        if EXEC_ESCAPED.contains(&character) {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

fn is_switched_on(entry: &str) -> bool {
    !entry
        .lines()
        .filter_map(|line| line.split_once('='))
        .any(|(key, value)| SWITCHED_OFF.contains(&(key.trim(), value.trim())))
}

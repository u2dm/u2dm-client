use std::slice;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, watch};
use tokio::time::timeout;
use zbus::Result;

use super::bus::{Bus, Prompt, PromptEnd};
use super::survey::Request;
use crate::domain::keyring::KeyringService;

const PROMPT_WAIT: Duration = Duration::from_mins(5);
const KDE_DEFAULT_WALLET: &str = "kdewallet";
const DEFAULT_KEYRING: &str = "Default keyring";

type Ending = watch::Receiver<Option<PromptEnd>>;

struct OpenPrompt {
    bus: Arc<Bus>,
    request: Request,
    ending: Ending,
}

impl OpenPrompt {
    fn still_asks(&self, bus: &Arc<Bus>, request: &Request) -> bool {
        Arc::ptr_eq(&self.bus, bus)
            && self.request == *request
            && self.ending.has_changed().is_ok()
            && self.ending.borrow().is_none()
    }
}

#[derive(Default)]
pub(super) struct Prompts {
    open: Mutex<Option<OpenPrompt>>,
}

impl Prompts {
    pub(super) async fn ask(
        &self,
        bus: Arc<Bus>,
        request: &Request,
        service: Option<KeyringService>,
    ) -> PromptEnd {
        match self.join_or_open(bus, request, service).await {
            Ok(Some(mut ending)) => ending
                .wait_for(Option::is_some)
                .await
                .map_or(PromptEnd::Unanswered, |end| {
                    end.unwrap_or(PromptEnd::Unanswered)
                }),
            Ok(None) => PromptEnd::Accepted,
            Err(e) => {
                tracing::warn!("the keyring could not ask for its password: {e}");
                PromptEnd::Failed
            }
        }
    }

    async fn join_or_open(
        &self,
        bus: Arc<Bus>,
        request: &Request,
        service: Option<KeyringService>,
    ) -> Result<Option<Ending>> {
        let mut open = self.open.lock().await;
        if let Some(prompt) = open
            .as_ref()
            .filter(|prompt| prompt.still_asks(&bus, request))
        {
            tracing::debug!("the keyring's prompt is already open");
            return Ok(Some(prompt.ending.clone()));
        }
        let prompt = match request {
            Request::Unlock(collection) => bus.unlock(slice::from_ref(collection)).await?,
            Request::AllowAccess(entries) => bus.unlock(entries).await?,
            Request::CreateDefault => bus.create_default(default_label(service)).await?,
        };
        let Some(prompt) = prompt else {
            return Ok(None);
        };
        let ending = follow_to_its_end(Arc::clone(&bus), prompt);
        *open = Some(OpenPrompt {
            bus,
            request: request.clone(),
            ending: ending.clone(),
        });
        Ok(Some(ending))
    }
}

fn follow_to_its_end(bus: Arc<Bus>, prompt: Prompt) -> Ending {
    let (end, ending) = watch::channel(None);
    tokio::spawn(async move {
        let how = match timeout(PROMPT_WAIT, bus.run_prompt(&prompt)).await {
            Ok(Ok(end)) => end,
            Ok(Err(e)) => {
                tracing::warn!("the keyring's prompt failed: {e}");
                PromptEnd::Failed
            }
            Err(_) => PromptEnd::Unanswered,
        };
        tracing::info!(?how, "the keyring's prompt ended");
        end.send_replace(Some(how));
    });
    ending
}

const fn default_label(service: Option<KeyringService>) -> &'static str {
    match service {
        Some(KeyringService::KdeWallet) => KDE_DEFAULT_WALLET,
        Some(KeyringService::GnomeKeyring | KeyringService::KeePassXc) | None => DEFAULT_KEYRING,
    }
}

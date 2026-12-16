use std::fmt;
use std::time::Duration;

use serde::de::DeserializeOwned;
use u2dm_probe::command::ProbeCommand;
use u2dm_probe::reply::StateReply;
use ureq::Agent;

const BODY_LIMIT: u64 = 256 * 1024 * 1024;
const OK: u16 = 200;
pub(crate) const CONFLICT: u16 = 409;

pub(crate) struct Probe {
    http: Agent,
    base: String,
}

pub(crate) enum ProbeError {
    Unreachable(String),
    Answered { status: u16, body: String },
    Malformed(String),
}

pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) body: String,
}

impl Probe {
    pub(crate) fn new(port: u16, patience: Duration) -> Self {
        Self {
            http: http_client(patience),
            base: format!("http://127.0.0.1:{port}"),
        }
    }

    pub(crate) fn json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ProbeError> {
        let answer = self.get(path)?;
        if answer.status != OK {
            return Err(ProbeError::Answered {
                status: answer.status,
                body: answer.body,
            });
        }
        serde_json::from_str(&answer.body)
            .map_err(|e| ProbeError::Malformed(format!("GET {path}: {e}")))
    }

    pub(crate) fn text(&self, path: &str) -> Result<String, ProbeError> {
        let answer = self.get(path)?;
        if answer.status == OK {
            Ok(answer.body)
        } else {
            Err(ProbeError::Answered {
                status: answer.status,
                body: answer.body,
            })
        }
    }

    pub(crate) fn state(&self, after: Option<(u64, Duration)>) -> Result<StateReply, ProbeError> {
        match after {
            None => self.json("/state"),
            Some((seq, budget)) => {
                self.json(&format!("/state?wait={seq}&ms={}", budget.as_millis()))
            }
        }
    }

    pub(crate) fn command(&self, op: ProbeCommand) -> Result<Answer, ProbeError> {
        let mut response = self
            .http
            .post(format!("{}/command", self.base))
            .send_json(op)
            .map_err(|e| ProbeError::Unreachable(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_string()
            .map_err(|e| ProbeError::Unreachable(e.to_string()))?;
        Ok(Answer { status, body })
    }

    fn get(&self, path: &str) -> Result<Answer, ProbeError> {
        let mut response = self
            .http
            .get(format!("{}{path}", self.base))
            .call()
            .map_err(|e| ProbeError::Unreachable(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_string()
            .map_err(|e| ProbeError::Unreachable(e.to_string()))?;
        Ok(Answer { status, body })
    }
}

pub(crate) fn http_client(patience: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(patience))
        .build()
        .into()
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "the probe did not answer: {reason}"),
            Self::Answered { status, body } => write!(f, "the probe answered {status}: {body}"),
            Self::Malformed(reason) => write!(f, "the probe's answer did not parse: {reason}"),
        }
    }
}

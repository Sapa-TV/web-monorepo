use std::error::Error as StdError;
use std::fmt::{self, Display};
use std::result::Result as StdResult;

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ApiErrorDetail {
    code: Option<String>,
    description: Option<String>,
}

impl ApiErrorDetail {
    pub fn from_body(body: &str) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            return Self::empty();
        };
        let code = string_field(&value, &["error", "error_code", "code"])
            .or_else(|| string_at(&value, "/error/code"));
        let description = string_field(&value, &["error_description", "error_msg", "message"])
            .or_else(|| string_at(&value, "/error/message"))
            .or_else(|| string_at(&value, "/error/error_msg"));
        Self { code, description }
    }

    pub fn empty() -> Self {
        Self {
            code: None,
            description: None,
        }
    }

    pub fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

impl Display for ApiErrorDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.code, &self.description) {
            (Some(code), Some(description)) if code != description => {
                write!(f, "{code}: {description}")
            }
            (Some(code), _) => write!(f, "{code}"),
            (None, Some(description)) => write!(f, "{description}"),
            (None, None) => Ok(()),
        }
    }
}

fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::to_string)
}

fn string_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[derive(Debug, Clone)]
pub enum Error {
    Http(String),
    Status(u16, ApiErrorDetail),
    Protocol(String),
}

impl Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(m) => write!(f, "http: {m}"),
            Error::Status(code, detail) => write!(f, "http status {code}: {detail}"),
            Error::Protocol(m) => write!(f, "protocol: {m}"),
        }
    }
}

impl Error {
    pub fn detail(body: &str) -> ApiErrorDetail {
        ApiErrorDetail::from_body(body)
    }
}

impl StdError for Error {}

pub type Result<T, E = Error> = StdResult<T, E>;

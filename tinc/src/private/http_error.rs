use std::collections::HashMap;

use axum::response::IntoResponse;

#[cfg(feature = "tonic")]
pub fn handle_tonic_status(status: &tonic::Status) -> axum::response::Response {
    use tonic_types::StatusExt;

    let code = HttpErrorResponseCode::from(status.code());
    let details = status.get_error_details();
    let details = HttpErrorResponseDetails::from(&details);
    HttpErrorResponse {
        message: status.message(),
        code,
        details,
    }
    .into_response()
}

pub fn handle_response_build_error(err: impl std::error::Error) -> axum::response::Response {
    HttpErrorResponse {
        message: &err.to_string(),
        code: HttpErrorResponseCode::Internal,
        details: Default::default(),
    }
    .into_response()
}

#[derive(Debug, serde_derive::Serialize)]
pub struct HttpErrorResponse<'a> {
    pub message: &'a str,
    pub code: HttpErrorResponseCode,
    #[serde(skip_serializing_if = "is_default")]
    pub details: HttpErrorResponseDetails<'a>,
}

impl axum::response::IntoResponse for HttpErrorResponse<'_> {
    fn into_response(self) -> axum::response::Response {
        let status = self.code.to_http_status();
        (status, axum::Json(self)).into_response()
    }
}

#[derive(Debug)]
pub enum HttpErrorResponseCode {
    Aborted,
    Cancelled,
    AlreadyExists,
    DataLoss,
    DeadlineExceeded,
    FailedPrecondition,
    Internal,
    InvalidArgument,
    NotFound,
    OutOfRange,
    PermissionDenied,
    ResourceExhausted,
    Unauthenticated,
    Unavailable,
    Unimplemented,
    Unknown,
    Ok,
}

impl serde::Serialize for HttpErrorResponseCode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.to_http_status()
            .as_str()
            .serialize(serializer)
            .map_err(serde::ser::Error::custom)
    }
}

impl HttpErrorResponseCode {
    pub fn to_http_status(&self) -> http::StatusCode {
        match self {
            Self::Aborted => {
                http::StatusCode::from_u16(499).unwrap_or(http::StatusCode::BAD_REQUEST)
            }
            Self::Cancelled => {
                http::StatusCode::from_u16(499).unwrap_or(http::StatusCode::BAD_REQUEST)
            }
            Self::AlreadyExists => http::StatusCode::ALREADY_REPORTED,
            Self::DataLoss => http::StatusCode::INTERNAL_SERVER_ERROR,
            Self::DeadlineExceeded => http::StatusCode::GATEWAY_TIMEOUT,
            Self::FailedPrecondition => http::StatusCode::PRECONDITION_FAILED,
            Self::Internal => http::StatusCode::INTERNAL_SERVER_ERROR,
            Self::InvalidArgument => http::StatusCode::BAD_REQUEST,
            Self::NotFound => http::StatusCode::NOT_FOUND,
            Self::OutOfRange => http::StatusCode::BAD_REQUEST,
            Self::PermissionDenied => http::StatusCode::FORBIDDEN,
            Self::ResourceExhausted => http::StatusCode::TOO_MANY_REQUESTS,
            Self::Unauthenticated => http::StatusCode::UNAUTHORIZED,
            Self::Unavailable => http::StatusCode::SERVICE_UNAVAILABLE,
            Self::Unimplemented => http::StatusCode::NOT_IMPLEMENTED,
            Self::Unknown => http::StatusCode::INTERNAL_SERVER_ERROR,
            Self::Ok => http::StatusCode::OK,
        }
    }
}

#[cfg(feature = "tonic")]
impl From<tonic::Code> for HttpErrorResponseCode {
    fn from(code: tonic::Code) -> Self {
        match code {
            tonic::Code::Aborted => Self::Aborted,
            tonic::Code::Cancelled => Self::Cancelled,
            tonic::Code::AlreadyExists => Self::AlreadyExists,
            tonic::Code::DataLoss => Self::DataLoss,
            tonic::Code::DeadlineExceeded => Self::DeadlineExceeded,
            tonic::Code::FailedPrecondition => Self::FailedPrecondition,
            tonic::Code::Internal => Self::Internal,
            tonic::Code::InvalidArgument => Self::InvalidArgument,
            tonic::Code::NotFound => Self::NotFound,
            tonic::Code::OutOfRange => Self::OutOfRange,
            tonic::Code::PermissionDenied => Self::PermissionDenied,
            tonic::Code::ResourceExhausted => Self::ResourceExhausted,
            tonic::Code::Unauthenticated => Self::Unauthenticated,
            tonic::Code::Unavailable => Self::Unavailable,
            tonic::Code::Unimplemented => Self::Unimplemented,
            tonic::Code::Unknown => Self::Unknown,
            tonic::Code::Ok => Self::Ok,
        }
    }
}

fn is_default<T>(t: &T) -> bool
where
    T: Default + PartialEq,
{
    t == &T::default()
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseDetails<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub retry: HttpErrorResponseRetry,
    #[serde(skip_serializing_if = "is_default")]
    pub debug: HttpErrorResponseDebug<'a>,
    #[serde(skip_serializing_if = "is_default")]
    pub quota: Vec<HttpErrorResponseQuotaViolation<'a>>,
    #[serde(skip_serializing_if = "is_default")]
    pub error: HttpErrorResponseError<'a>,
    #[serde(skip_serializing_if = "is_default")]
    pub precondition: Vec<HttpErrorResponsePreconditionViolation<'a>>,
    #[serde(skip_serializing_if = "is_default")]
    pub request: HttpErrorResponseRequest<'a>,
    #[serde(skip_serializing_if = "is_default")]
    pub resource: HttpErrorResponseResource<'a>,
    #[serde(skip_serializing_if = "is_default")]
    pub help: Vec<HttpErrorResponseHelpLink<'a>>,
    #[serde(skip_serializing_if = "is_default")]
    pub localized: HttpErrorResponseLocalized<'a>,
}

#[cfg(feature = "tonic")]
impl<'a> From<&'a tonic_types::ErrorDetails> for HttpErrorResponseDetails<'a> {
    fn from(value: &'a tonic_types::ErrorDetails) -> Self {
        Self {
            retry: HttpErrorResponseRetry::from(value.retry_info()),
            debug: HttpErrorResponseDebug::from(value.debug_info()),
            quota: HttpErrorResponseQuota::from(value.quota_failure()).violations,
            error: HttpErrorResponseError::from(value.error_info()),
            precondition: HttpErrorResponsePrecondition::from(value.precondition_failure())
                .violations,
            request: HttpErrorResponseRequest::from((value.bad_request(), value.request_info())),
            resource: HttpErrorResponseResource::from(value.resource_info()),
            help: HttpErrorResponseHelp::from(value.help()).links,
            localized: HttpErrorResponseLocalized::from(value.localized_message()),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseRetry {
    #[serde(skip_serializing_if = "is_default")]
    pub after: Option<std::time::Duration>,
    #[serde(skip_serializing_if = "is_default")]
    pub at: Option<chrono::DateTime<chrono::Utc>>,
}

#[cfg(feature = "tonic")]
impl From<Option<&tonic_types::RetryInfo>> for HttpErrorResponseRetry {
    fn from(retry_info: Option<&tonic_types::RetryInfo>) -> Self {
        Self {
            after: retry_info.and_then(|ri| ri.retry_delay),
            at: retry_info.and_then(|ri| ri.retry_delay).map(|d| {
                let now = chrono::Utc::now();
                now + d
            }),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseDebug<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub stack: &'a [String],
    #[serde(skip_serializing_if = "is_default")]
    pub details: &'a str,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::DebugInfo>> for HttpErrorResponseDebug<'a> {
    fn from(debug_info: Option<&'a tonic_types::DebugInfo>) -> Self {
        Self {
            stack: debug_info.as_ref().map_or(&[], |d| &d.stack_entries),
            details: debug_info.as_ref().map_or("", |d| &d.detail),
        }
    }
}

#[derive(Default)]
pub struct HttpErrorResponseQuota<'a> {
    pub violations: Vec<HttpErrorResponseQuotaViolation<'a>>,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::QuotaFailure>> for HttpErrorResponseQuota<'a> {
    fn from(quota_failure: Option<&'a tonic_types::QuotaFailure>) -> Self {
        Self {
            violations: quota_failure.as_ref().map_or_else(Vec::new, |qf| {
                qf.violations
                    .iter()
                    .map(|violation| HttpErrorResponseQuotaViolation {
                        subject: &violation.subject,
                        description: &violation.description,
                    })
                    .filter(|violation| !is_default(violation))
                    .collect()
            }),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseQuotaViolation<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub subject: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub description: &'a str,
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseError<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub reason: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub domain: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub metadata: HashMap<&'a str, &'a str>,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::ErrorInfo>> for HttpErrorResponseError<'a> {
    fn from(error_info: Option<&'a tonic_types::ErrorInfo>) -> Self {
        Self {
            reason: error_info.map_or("", |ei| ei.reason.as_str()),
            domain: error_info.map_or("", |ei| ei.domain.as_str()),
            metadata: error_info
                .map(|ei| {
                    ei.metadata
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .filter(|kv| !is_default(kv))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

pub struct HttpErrorResponsePrecondition<'a> {
    pub violations: Vec<HttpErrorResponsePreconditionViolation<'a>>,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::PreconditionFailure>> for HttpErrorResponsePrecondition<'a> {
    fn from(precondition_failure: Option<&'a tonic_types::PreconditionFailure>) -> Self {
        Self {
            violations: precondition_failure.as_ref().map_or_else(Vec::new, |pf| {
                pf.violations
                    .iter()
                    .map(|violation| HttpErrorResponsePreconditionViolation {
                        type_: &violation.r#type,
                        subject: &violation.subject,
                        description: &violation.description,
                    })
                    .filter(|violation| !is_default(violation))
                    .collect()
            }),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponsePreconditionViolation<'a> {
    #[serde(skip_serializing_if = "is_default", rename = "type")]
    pub type_: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub subject: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub description: &'a str,
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseRequest<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub violations: Vec<HttpErrorResponseRequestViolation<'a>>,
    #[serde(skip_serializing_if = "is_default")]
    pub id: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub serving_data: &'a str,
}

#[cfg(feature = "tonic")]
impl<'a>
    From<(
        Option<&'a tonic_types::BadRequest>,
        Option<&'a tonic_types::RequestInfo>,
    )> for HttpErrorResponseRequest<'a>
{
    fn from(
        (bad_request, request_info): (
            Option<&'a tonic_types::BadRequest>,
            Option<&'a tonic_types::RequestInfo>,
        ),
    ) -> Self {
        Self {
            violations: bad_request
                .as_ref()
                .map(|br| {
                    br.field_violations
                        .iter()
                        .map(|violation| HttpErrorResponseRequestViolation {
                            field: &violation.field,
                            description: &violation.description,
                        })
                        .filter(|violation| {
                            !violation.field.is_empty() && !violation.description.is_empty()
                        })
                        .collect()
                })
                .unwrap_or_default(),
            id: request_info.map_or("", |ri| ri.request_id.as_str()),
            serving_data: request_info.map_or("", |ri| ri.serving_data.as_str()),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseRequestViolation<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub field: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub description: &'a str,
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseResource<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub name: &'a str,
    #[serde(skip_serializing_if = "is_default", rename = "type")]
    pub type_: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub owner: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub description: &'a str,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::ResourceInfo>> for HttpErrorResponseResource<'a> {
    fn from(resource_info: Option<&'a tonic_types::ResourceInfo>) -> Self {
        Self {
            name: resource_info.map_or("", |ri| ri.resource_name.as_str()),
            type_: resource_info.map_or("", |ri| ri.resource_type.as_str()),
            owner: resource_info.map_or("", |ri| ri.owner.as_str()),
            description: resource_info.map_or("", |ri| ri.description.as_str()),
        }
    }
}

pub struct HttpErrorResponseHelp<'a> {
    pub links: Vec<HttpErrorResponseHelpLink<'a>>,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::Help>> for HttpErrorResponseHelp<'a> {
    fn from(help: Option<&'a tonic_types::Help>) -> Self {
        Self {
            links: help.as_ref().map_or_else(Vec::new, |h| {
                h.links
                    .iter()
                    .map(|link| HttpErrorResponseHelpLink {
                        description: &link.description,
                        url: &link.url,
                    })
                    .filter(|link| !is_default(link))
                    .collect()
            }),
        }
    }
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseHelpLink<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub description: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub url: &'a str,
}

#[derive(Debug, serde_derive::Serialize, Default, PartialEq)]
pub struct HttpErrorResponseLocalized<'a> {
    #[serde(skip_serializing_if = "is_default")]
    pub locale: &'a str,
    #[serde(skip_serializing_if = "is_default")]
    pub message: &'a str,
}

#[cfg(feature = "tonic")]
impl<'a> From<Option<&'a tonic_types::LocalizedMessage>> for HttpErrorResponseLocalized<'a> {
    fn from(localized_message: Option<&'a tonic_types::LocalizedMessage>) -> Self {
        Self {
            locale: localized_message.map_or("", |lm| lm.locale.as_str()),
            message: localized_message.map_or("", |lm| lm.message.as_str()),
        }
    }
}

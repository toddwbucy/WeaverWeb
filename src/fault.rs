//! The crate's one answer to a fault, shared by every surface.
//!
//! **The chain goes to the log and the response stays generic.** A query's
//! text, a filesystem path, or an upstream's detail is a thing an operator
//! reads in a log and never a thing a browser is handed, and this type
//! carries that posture for every surface. A write whose outcome is not known
//! has one fixed sentence of its own, since a person who reads it as failed asks
//! again for what may stand.
//!
//! It lives at the crate root so that one posture serves every module that
//! answers a browser, since two copies of one posture drift apart the first
//! time either is touched.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// A fault, carrying its chain for the log and nothing for the browser.
pub struct Fault(pub anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for Fault {
    fn from(error: E) -> Self {
        Fault(error.into())
    }
}

/// **What a write that may have landed answers** (Spec 2.13; issue #527).
pub(crate) const UNKNOWN: &str = "It is not known whether this was written: the store did not say. It may still land a moment from now. Load the page again and read what stands there before you ask again.";

/// The mark of an answer that says [`UNKNOWN`] or a surface's own words for it.
#[derive(Clone, Copy)]
struct NotKnown;

/// **Whether an answer says that its write may have landed**: one who reads
/// a refusal by its status asks this first, since such a write is not one
/// that was refused, nor one that failed.
pub(crate) fn not_known(answer: &Response) -> bool {
    answer.extensions().get::<NotKnown>().is_some()
}

impl IntoResponse for Fault {
    fn into_response(self) -> Response {
        self.saying(UNKNOWN)
    }
}

impl Fault {
    /// **The answer, `unknown` where the commit may have landed**
    /// (`store::commit::OutcomeUnknown`). That one is 503, which a page that
    /// posts without a load draws, as it draws no 500. **It is drawn above
    /// what stands there** and replaces nothing, so a form keeps its text.
    pub(crate) fn saying(self, unknown: &'static str) -> Response {
        tracing::error!(error = ?self.0, "a surface met a fault");
        if self.0.is::<crate::store::commit::OutcomeUnknown>() {
            let above = [("hx-reswap", "afterbegin")];
            let mut answer = (StatusCode::SERVICE_UNAVAILABLE, above, unknown).into_response();
            answer.extensions_mut().insert(NotKnown);
            return answer;
        }
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "the request could not be served",
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::commit::OutcomeUnknown;

    /// **Every surface's fault says a write that may have landed as such**,
    /// under whatever context its error came, and no other error so.
    ///
    /// Perturbations: answer both alike; read the error's outermost cause
    /// alone; name no place for the words, and they replace the form.
    #[tokio::test]
    async fn a_fault_says_an_outcome_that_is_not_known() {
        let said = async |e: anyhow::Error| {
            let answer = Fault(e).into_response();
            let status = answer.status();
            let above = answer
                .headers()
                .get("hx-reswap")
                .map(|v| v.to_str().unwrap());
            let above = above == Some("afterbegin");
            assert_eq!(
                (above, not_known(&answer)),
                (status == StatusCode::SERVICE_UNAVAILABLE, above)
            );
            let body = axum::body::to_bytes(answer.into_body(), 4096).await;
            (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
        };
        let unknown = || anyhow::Error::new(OutcomeUnknown);
        for e in [unknown(), unknown().context("the pick")] {
            assert_eq!(
                said(e).await,
                (StatusCode::SERVICE_UNAVAILABLE, UNKNOWN.to_owned())
            );
        }
        assert_eq!(
            said(anyhow::anyhow!("the store's own words")).await,
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "the request could not be served".to_owned()
            )
        );
    }
}

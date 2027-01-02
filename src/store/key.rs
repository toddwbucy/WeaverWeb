//! The identities of the store's rows, each a type of its own (`weaver-web-Spec`
//! section 2): an agent's, which this store spells, and a run's, which the
//! record spells. A function that takes one cannot be handed the other, and the
//! compiler holds that rather than a test.

pub(crate) use crate::link::names::shaped;
use serde::{Deserialize, Serialize};

macro_rules! identity {
    ($t:ty, $prefix:literal, $what:literal) => {
        impl $t {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::str::FromStr for $t {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                if shaped($prefix, s) {
                    Ok(Self(s.to_owned()))
                } else {
                    Err(format!(concat!("not ", $what, ": {}"), s))
                }
            }
        }

        impl TryFrom<&str> for $t {
            type Error = String;
            fn try_from(s: &str) -> Result<Self, Self::Error> {
                s.parse()
            }
        }

        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                s.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}

identity!(AgentId, "ag-", "an agent's identity");

/// A registered agent's identity, spelled `ag-` and sixteen hex per section
/// 2.12, the register of agents.
///
/// A run's identity does not resolve to an agent's, and the compiler says so
/// rather than the database:
///
/// ```compile_fail,E0308
/// use weaver_web::store::{RunId, Store};
/// # async fn f(store: Store, run: RunId) {
/// store.agent(&run).await.unwrap();
/// # }
/// ```
///
/// The same call with an `AgentId` compiles:
///
/// ```no_run
/// use weaver_web::store::{AgentId, Store};
/// # async fn f(store: Store, agent: AgentId) {
/// store.agent(&agent).await.unwrap();
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct AgentId(String);

impl std::fmt::Display for AgentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A run's identity as the record spells it.
///
/// **It carries no prefix and that is the convention rather than an
/// exception to it**, per section 2: a run is a row this crate received, so
/// its identity is the record's spelling and never one this store invented.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunId(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    /// **A string becomes an identity only if it is spelled for its kind**,
    /// per `weaver-web-Spec` section 2, and that is what makes the section's
    /// claim true of the value and not only of the type.
    ///
    /// Perturbation: return `Ok(Self(s.to_owned()))` unconditionally and a
    /// setup's identity parses as an agent's, as does a query string's
    /// nonsense, and the register answers no such agent for all of them.
    ///
    /// conforms: web-an-authored-identity-says-what-it-addresses
    #[test]
    fn a_string_becomes_an_identity_only_when_it_is_spelled_for_its_kind() {
        let agent: AgentId = "ag-0123456789abcdef".parse().unwrap();
        assert_eq!(agent.as_str(), "ag-0123456789abcdef");

        // **A run's identity is not shaped and must not be**, per section
        // 2.2: it is the record's spelling, so there is nothing to validate
        // against and a check here would refuse real runs.
        let spelled = "2026-09-08T05:06:48.865Z-karl-646bf4eb0582c253";
        assert_eq!(
            RunId(spelled.into()).0,
            spelled,
            "taken as the record spells it"
        );

        for wrong in [
            "st-0123456789abcdef",  // another kind's, which is the whole point
            "ag-0123456789ABCDEF",  // upper hex, which the domain does not admit
            "ag-0123456789abcde",   // fifteen
            "ag-0123456789abcdef0", // seventeen
            "ag-0123456789abcdeg",  // not hex
            "ag-",
            "",
            "0123456789abcdef",
            spelled,
        ] {
            assert!(
                wrong.parse::<AgentId>().is_err(),
                "{wrong} must not be an agent's identity"
            );
        }

        // **Deserialization is the same boundary.** A derived impl would take
        // any string off a query or a body.
        assert!(serde_json::from_str::<AgentId>("\"ag-0123456789abcdef\"").is_ok());
        assert!(serde_json::from_str::<AgentId>("\"st-0123456789abcdef\"").is_err());
    }
}

//! conforms: web-a-hooks-session-asks-only-the-listed-asks
//! conforms: web-a-hooks-ask-is-audited-as-its-person
//! conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
//!
//! **The loop's four asks at the hooks' door** (Spec 2.17): `save_loop`,
//! `stage_loop`, `stage_removal` and `stage_withdraw`. The save takes the
//! loop editor's Save's checks (Spec 6.5, act c). **A session stages, and a
//! person installs** (the operator's ruling of 2026-12-24): a staging writes
//! a request for a person's Install or Remove on the agent page and asks
//! admin-con nothing, and a withdrawal ends the person's own. Each takes
//! `operator` on the agent, as a save does, the person's enabled flag
//! standing in for a session's check. Every act runs past the door's first
//! record of the ask, in the task that writes its outcome; each ask's own
//! records are its own beside it.

use base64::Engine;

use super::door::Asked;
use super::{ABSENT, Answer};
use crate::claude::asks::{Answer as ServiceAnswer, Ask, ConsoleAsk};
use crate::store::audit::{Principal, Target};
use crate::store::loop_request::{Kind, Refused, STAGE_ACTION, Stage, Staged, WITHDRAW_ACTION};
use crate::store::loop_text::{HooksSave, Saved};

/// **A staging's refusal for want of `operator`**, said.
pub const NOT_OPERATOR: &str = "only a person holding operator on the agent stages or withdraws";
/// **A withdrawal of a name with no open request**, said.
pub const NONE_OPEN: &str = "no request of that loop's name is open on this agent";
/// **A withdrawal of another person's staging**, said.
pub const NOT_YOURS: &str = "another person staged the open request of that name, so it is theirs to withdraw or a person's to dismiss";
/// **What a staging says of who carries it out** (Spec 2.17).
pub const A_PERSON_CARRIES_IT_OUT: &str = "A person carries it out from the agent page's Loop lane, under their own session; this session does not.";

/// **A save that found the head moved**, naming the head now standing.
fn changed(head: Option<(String, i32)>) -> Answer {
    Answer::refused(
        "changed",
        match head {
            Some((loop_id, version)) => {
                format!("the head is now {loop_id}, version {version}; nothing was saved")
            }
            None => "no version of the loop is saved; nothing was saved".to_owned(),
        },
    )
}

impl Asked {
    /// **`save_loop`** (Spec 2.17): the file read through `weaver-claude`'s
    /// `read`, judged as the loop editor's Save judges it, and saved as the
    /// agent's next loop version where the head is still the one `expected`
    /// names; its session, turn and path recorded with it.
    pub(super) async fn save_loop(&self, path: &str, expected: &str) -> Answer {
        let store = &self.door.store;
        match store.roles_on(&self.person, &self.agent).await {
            Ok(roles) if roles.iter().any(|r| r == "operator") => {}
            Ok(_) => {
                return Answer::refused(
                    "not_granted",
                    "only a person holding operator on the agent saves its loop",
                );
            }
            Err(e) => {
                tracing::error!("a hooks save_loop's grant could not be read: {e:#}");
                return super::door::unavailable();
            }
        }
        let ask = ConsoleAsk::Claude(Ask::Read {
            path: path.to_owned(),
            agent: Some(self.agent.as_str().to_owned()),
        });
        let raw = match self.door.client.ask(&ask).await {
            Ok(ServiceAnswer::File { bytes, .. }) => {
                match base64::engine::general_purpose::STANDARD.decode(bytes) {
                    Ok(raw) => raw,
                    Err(_) => {
                        return Answer::refused("unavailable", "the service's file did not decode");
                    }
                }
            }
            Ok(ServiceAnswer::Refused { word, message }) => return Answer::refused(&word, message),
            Ok(_) => {
                return Answer::refused(
                    "unavailable",
                    "the service answered with another kind of answer",
                );
            }
            Err(unanswered) => return Answer::refused("unavailable", unanswered.to_string()),
        };
        let text = match crate::surfaces::loop_page::judged(raw) {
            Ok(text) => text,
            Err(why) => return Answer::refused("not_a_wire_file", why),
        };
        let head = match store.loop_head(&self.agent).await {
            Ok(head) => head.map(|h| (h.loop_id, h.version)),
            Err(e) => {
                tracing::error!("a hooks save_loop's head could not be read: {e:#}");
                return super::door::unavailable();
            }
        };
        let read = match (&head, expected) {
            (None, ABSENT) => 0,
            (Some((loop_id, version)), named) if loop_id == named => *version,
            _ => return changed(head),
        };
        let written = async {
            let loop_id = store.mint_key("lp").await?;
            let turn = store.hooks_session_turn(&self.agent, &self.session).await?;
            let first = store
                .loop_save_first_by_hooks(&self.person, &self.session, &loop_id, &text)
                .await?;
            Ok::<_, anyhow::Error>((loop_id, turn, first))
        };
        let (loop_id, turn, first) = match written.await {
            Ok(done) => done,
            Err(e) => {
                tracing::error!("a hooks save_loop's first record was not written: {e:#}");
                return super::door::unavailable();
            }
        };
        let hooks = HooksSave {
            session: &self.session,
            turn,
            path,
        };
        let landed = store
            .save_loop_by_hooks(
                &hooks,
                &self.person,
                &self.agent,
                read,
                &loop_id,
                &text,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&landed);
        match landed {
            Ok(Saved::Done { version }) => Answer::Saved {
                loop_id,
                version,
                sha256: crate::store::loop_text::digest(&text),
                bytes: text.len() as u64,
            },
            Ok(refused) => {
                if let Err(e) = store.audit_outcome(&first, false).await {
                    tracing::error!("the outcome record of {first} was not written: {e:#}");
                }
                match refused {
                    Saved::AuthorityGone => Answer::refused(
                        "not_granted",
                        "the person or their operator grant ended before the save",
                    ),
                    _ => changed(
                        store
                            .loop_head(&self.agent)
                            .await
                            .ok()
                            .flatten()
                            .map(|h| (h.loop_id, h.version)),
                    ),
                }
            }
            Err(e) => {
                tracing::error!("a hooks save_loop was not saved: {e:#}");
                // **No outcome where the commit's fate is unknown** (Spec
                // 2.13): the version may stand, so neither the save's record
                // nor the door's takes one (the Planner's review of #509).
                if unknown {
                    self.fate_unknown();
                } else if let Err(e) = store.audit_outcome(&first, false).await {
                    tracing::error!("the outcome record of {first} was not written: {e:#}");
                }
                super::door::unavailable()
            }
        }
    }

    /// **The staging's principal**: the person, by the method `hooks` with
    /// the session's claim.
    fn principal(&self) -> Principal<'_> {
        Principal::Hooks {
            person_id: &self.person,
            session: &self.session,
        }
    }

    /// **A refusal before the staging's first record**: one refusal record
    /// of the action, on the agent, and the answer.
    async fn refused_once(&self, action: &str, word: &str, message: &str) -> Answer {
        if let Err(e) = self
            .door
            .store
            .audit_refusal(
                self.principal(),
                Target::Agent(self.agent.as_str()),
                action,
                word,
            )
            .await
        {
            tracing::error!("a hooks {action}'s refusal record was not written: {e:#}");
            return super::door::unavailable();
        }
        Answer::refused(word, message)
    }

    /// **Whether the person holds `operator` on the agent**, as a save
    /// asks: none where it could not be read.
    async fn operator(&self) -> Option<bool> {
        match self.door.store.roles_on(&self.person, &self.agent).await {
            Ok(roles) => Some(roles.iter().any(|r| r == "operator")),
            Err(e) => {
                tracing::error!("a hooks staging's grant could not be read: {e:#}");
                None
            }
        }
    }

    /// **A write's own refusal under its transaction**, after its first
    /// record: the record takes `failed`, and the answer says why.
    async fn refused_in_write(&self, first: &str, refused: Refused) -> Answer {
        if let Err(e) = self.door.store.audit_outcome(first, false).await {
            tracing::error!("the outcome record of {first} was not written: {e:#}");
        }
        match refused {
            Refused::AuthorityGone => Answer::refused(
                "not_granted",
                "the person or their operator grant ended before the write",
            ),
            Refused::AgentGone => Answer::refused("not_paired", super::NOT_PAIRED),
            Refused::NotHooks => Answer::refused("not_this_path", super::notes::COLUMN_HOLDS),
            Refused::NoSuchVersion => {
                Answer::refused("not_found", crate::surfaces::loop_install::NO_SUCH_VERSION)
            }
            Refused::NotFound | Refused::Ended(_) => Answer::refused("not_found", NONE_OPEN),
            Refused::NotYours => Answer::refused("not_yours", NOT_YOURS),
        }
    }

    /// **A write whose error may have left it standing**: the records take
    /// no outcome where its commit's fate is unknown, else `failed`.
    async fn write_failed(&self, first: &str, unknown: bool, e: &anyhow::Error) -> Answer {
        tracing::error!("a hooks staging was not written: {e:#}");
        if unknown {
            self.fate_unknown();
        } else if let Err(e) = self.door.store.audit_outcome(first, false).await {
            tracing::error!("the outcome record of {first} was not written: {e:#}");
        }
        super::door::unavailable()
    }

    /// **`stage_loop <name> <cap> <version>`** (Spec 2.17): the saved
    /// version staged for a person's install under `name` at `cap`, the
    /// version resolved among the agent's own, else `not_found` with the
    /// install's own sentence. It installs nothing and asks admin-con
    /// nothing.
    pub(super) async fn stage_loop(&self, name: &str, cap: u64, version: &str) -> Answer {
        let store = &self.door.store;
        match self.operator().await {
            Some(true) => {}
            Some(false) => {
                return self
                    .refused_once(STAGE_ACTION, "not_granted", NOT_OPERATOR)
                    .await;
            }
            None => return super::door::unavailable(),
        }
        let saved = match store.loop_version(&self.agent, version).await {
            Ok(Some(saved)) => saved,
            Ok(None) => {
                return self
                    .refused_once(
                        STAGE_ACTION,
                        "not_found",
                        crate::surfaces::loop_install::NO_SUCH_VERSION,
                    )
                    .await;
            }
            Err(e) => {
                tracing::error!("a hooks stage_loop's version could not be read: {e:#}");
                return super::door::unavailable();
            }
        };
        let first = match store
            .audit_first(self.principal(), Target::Loop(&saved.loop_id), STAGE_ACTION)
            .await
        {
            Ok(first) => first,
            Err(e) => {
                tracing::error!("a hooks stage_loop's first record was not written: {e:#}");
                return super::door::unavailable();
            }
        };
        let stage = Stage {
            agent: &self.agent,
            person: &self.person,
            session: &self.session,
            kind: Kind::Install,
            name,
            max_decodes: Some(cap),
            loop_id: Some(&saved.loop_id),
            first: &first,
        };
        let written = store.stage_loop_request(&stage).await;
        let unknown = crate::store::commit::outcome_unknown(&written);
        match written {
            Ok(Ok(staged)) => {
                let said = format!(
                    "an install of the saved version {} ({}, sha256 {}) as the loop {name} at max_decodes {cap}",
                    saved.version, saved.loop_id, saved.sha256
                );
                staged_answer(staged, Kind::Install, name, said, |a| {
                    if let Answer::Staged { install, .. } = a {
                        *install = Some(Box::new(super::StagedInstall {
                            max_decodes: cap,
                            loop_id: saved.loop_id.clone(),
                            version: saved.version,
                            sha256: saved.sha256.clone(),
                        }));
                    }
                })
            }
            Ok(Err(refused)) => self.refused_in_write(&first, refused).await,
            Err(e) => self.write_failed(&first, unknown, &e).await,
        }
    }

    /// **`stage_removal <name>`** (Spec 2.17): the removal of the loop laid
    /// as `name` staged for a person's Remove, the name judged by the
    /// grammar alone. It removes nothing and asks admin-con nothing.
    pub(super) async fn stage_removal(&self, name: &str) -> Answer {
        let store = &self.door.store;
        match self.operator().await {
            Some(true) => {}
            Some(false) => {
                return self
                    .refused_once(STAGE_ACTION, "not_granted", NOT_OPERATOR)
                    .await;
            }
            None => return super::door::unavailable(),
        }
        let first = match store
            .audit_first(
                self.principal(),
                Target::Agent(self.agent.as_str()),
                STAGE_ACTION,
            )
            .await
        {
            Ok(first) => first,
            Err(e) => {
                tracing::error!("a hooks stage_removal's first record was not written: {e:#}");
                return super::door::unavailable();
            }
        };
        let stage = Stage {
            agent: &self.agent,
            person: &self.person,
            session: &self.session,
            kind: Kind::Removal,
            name,
            max_decodes: None,
            loop_id: None,
            first: &first,
        };
        let written = store.stage_loop_request(&stage).await;
        let unknown = crate::store::commit::outcome_unknown(&written);
        match written {
            Ok(Ok(staged)) => staged_answer(
                staged,
                Kind::Removal,
                name,
                format!("the removal of the loop {name}"),
                |_| {},
            ),
            Ok(Err(refused)) => self.refused_in_write(&first, refused).await,
            Err(e) => self.write_failed(&first, unknown, &e).await,
        }
    }

    /// **`stage_withdraw <name>`** (Spec 2.17): the open request of `name`,
    /// of either kind, ended `withdrawn` where the mapped person staged it;
    /// `not_yours` for another person's and `not_found` where none is open,
    /// each one refusal record. It asks admin-con nothing.
    pub(super) async fn stage_withdraw(&self, name: &str) -> Answer {
        let store = &self.door.store;
        match self.operator().await {
            Some(true) => {}
            Some(false) => {
                return self
                    .refused_once(WITHDRAW_ACTION, "not_granted", NOT_OPERATOR)
                    .await;
            }
            None => return super::door::unavailable(),
        }
        match store.open_loop_request_named(&self.agent, name).await {
            Ok(Some(open)) if open.person_id == self.person => {}
            Ok(Some(_)) => {
                return self
                    .refused_once(WITHDRAW_ACTION, "not_yours", NOT_YOURS)
                    .await;
            }
            Ok(None) => {
                return self
                    .refused_once(WITHDRAW_ACTION, "not_found", NONE_OPEN)
                    .await;
            }
            Err(e) => {
                tracing::error!("a hooks stage_withdraw's request could not be read: {e:#}");
                return super::door::unavailable();
            }
        }
        let first = match store
            .audit_first(
                self.principal(),
                Target::Agent(self.agent.as_str()),
                WITHDRAW_ACTION,
            )
            .await
        {
            Ok(first) => first,
            Err(e) => {
                tracing::error!("a hooks stage_withdraw's first record was not written: {e:#}");
                return super::door::unavailable();
            }
        };
        let written = store
            .withdraw_loop_request(&self.agent, &self.person, name, &first)
            .await;
        let unknown = crate::store::commit::outcome_unknown(&written);
        match written {
            Ok(Ok(ended)) => Answer::Withdrawn {
                text: format!(
                    "Withdrawn: the request {} for {}. No person is asked to carry it out now.",
                    ended.request_id,
                    ended.said()
                ),
                request: ended.request_id,
            },
            Ok(Err(refused)) => self.refused_in_write(&first, refused).await,
            Err(e) => self.write_failed(&first, unknown, &e).await,
        }
    }
}

/// **A staging's answer** (Spec 2.17): what was staged, that a person
/// carries it out and the session does not, and the open request of the
/// name it replaced, of either kind.
fn staged_answer(
    staged: Staged,
    kind: Kind,
    name: &str,
    said: String,
    fill: impl FnOnce(&mut Answer),
) -> Answer {
    let replaced = staged
        .replaced
        .as_ref()
        .map(|r| format!("the request {} for {}", r.request_id, r.said()));
    let mut text = format!(
        "Staged as the request {}: {said}. {A_PERSON_CARRIES_IT_OUT}",
        staged.request_id
    );
    if let Some(replaced) = &replaced {
        text.push_str(&format!(" It replaced {replaced}."));
    }
    let mut answer = Answer::Staged {
        request: staged.request_id,
        kind,
        name: name.to_owned(),
        install: None,
        replaced,
        text,
    };
    fill(&mut answer);
    answer
}

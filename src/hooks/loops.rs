//! conforms: web-a-hooks-session-asks-only-the-listed-asks
//! conforms: web-a-hooks-ask-is-audited-as-its-person
//!
//! **The loop's five asks at the hooks' door** (Spec 2.17): `save_loop`,
//! `loops`, `read_loop`, `install_loop` and `remove_loop`. Each is one a
//! person does by hand on the agent page, with the same checks: the save
//! takes the loop editor's Save's (Spec 6.5, act c), and the four through
//! admin-con take act (d)'s, through the listener's held ask as the
//! person's own ask (`Asker::hooks`), principal the hooks', the person's
//! enabled flag standing in for a session's check under the ask's hold.
//! Every act runs past the door's first record of the ask, in the task
//! that writes its outcome; each ask's own records are its own beside it.

use base64::Engine;

use super::door::Asked;
use super::{ABSENT, Answer};
use crate::claude::asks::{Answer as ServiceAnswer, Ask, ConsoleAsk};
use crate::link::listener::{Act, Asker, LoopBack, LoopName, LoopsBack, VerbError};
use crate::store::loop_text::{HooksSave, Saved};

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

/// **A held ask's refusal as the door says it**, by a word of its own and
/// the listener's sentence, which names no text the ask carried.
fn refused_word(e: &VerbError) -> Answer {
    let word = match e {
        VerbError::Shed | VerbError::Busy | VerbError::AlreadyAsked { .. } => "busy",
        VerbError::NoGrant | VerbError::NotGranted { .. } | VerbError::OutsideCeiling { .. } => {
            "not_granted"
        }
        VerbError::NotConnected => "not_connected",
        VerbError::Fault(_) => "fault",
        _ => "unavailable",
    };
    Answer::refused(word, e.to_string())
}

/// **The share of the silence bound an acting ask waits for admin's answer**
/// (the Planner's review of #509): half. The wait runs under the agent's
/// reservation, and a person's switch of the path waits for that
/// reservation inside its own bound, the silence bound; at half, a switch
/// asked while the act waits keeps the other half for its own record, the
/// service's act and its write. Acts queued behind the holder let a
/// waiting switch go first (`door`'s `held_act`), so one act is the most
/// ahead of it.
const ADMIN_SHARE: u32 = 2;

/// admin's object, as the answer carries it.
fn admin(outcome: &crate::link::frames::VerbOutcome, gate: Option<String>) -> Answer {
    Answer::Admin {
        exit_code: outcome.exit_code,
        object: outcome.answer.clone(),
        gate,
    }
}

impl Asked {
    /// **A held ask's refusal**, and where admin's outcome is unknown, its
    /// fate unknown, so the door's record takes no outcome: the verb sent
    /// and never answered, or answered `unknown`, `fault` or `not_landed`,
    /// by the console's own classifier (CodeRabbit's review of #509). A
    /// refusal before the ask ran, `not_started` among them, is `failed`.
    /// An ask the listener refused past the door's deadline,
    /// `PastAskersDeadline` or `Stalled` where its own bound was the
    /// earlier, was never enqueued, and is said so.
    fn verb_refused(&self, e: &VerbError) -> Answer {
        if crate::surfaces::loop_install::unconfirmed(e) {
            self.fate_unknown();
        }
        if matches!(e, VerbError::Stalled | VerbError::PastAskersDeadline)
            && tokio::time::Instant::now() >= self.until()
        {
            return self.not_asked();
        }
        refused_word(e)
    }

    /// [`ADMIN_SHARE`] of the silence bound.
    fn share(&self) -> std::time::Duration {
        self.door.seams.asker.silence() / ADMIN_SHARE
    }

    /// **The act's one deadline through admin-con** (Spec 2.17; CodeRabbit's
    /// review of #509): [`ADMIN_SHARE`] of the silence bound from the
    /// reservation's taking, over the act's own reads, the listener's ask
    /// to its enqueue (`Listener::ask_under_by`) and the wait for admin's
    /// answer alike.
    pub(super) fn until(&self) -> tokio::time::Instant {
        *self.held_at.get_or_init(tokio::time::Instant::now) + self.share()
    }

    /// **An act through admin-con stopped before its verb was enqueued**:
    /// nothing was sent, so the door's record is `failed`.
    fn not_asked(&self) -> Answer {
        Answer::refused(
            "unavailable",
            format!(
                "admin-con was not asked within {:?} of the act taking the agent's reservation, so the door stopped; nothing was sent",
                self.share()
            ),
        )
    }

    /// **A read of the act's own before its ask, bounded by
    /// [`Asked::until`]**: past it the door stops with nothing asked.
    pub(super) async fn prepared<T>(
        &self,
        read: impl std::future::Future<Output = T>,
    ) -> Result<T, Answer> {
        tokio::time::timeout_at(self.until(), read)
            .await
            .map_err(|_| self.not_asked())
    }

    /// **admin's answer, waited for to [`Asked::until`]** (Spec 2.17). Past
    /// it the door stops waiting and lets the reservation go: the verb has
    /// left the server, so a switch after it recalls nothing, its outcome is
    /// written at admin's answer whoever waits for it (`Enqueued`), and the
    /// door's record of the ask takes no outcome, its fate unknown here.
    async fn admin_waited<T>(
        &self,
        wait: impl std::future::Future<Output = Result<T, VerbError>>,
    ) -> Result<T, Answer> {
        let share = self.share();
        match tokio::time::timeout_at(self.until(), wait).await {
            Ok(Ok(back)) => Ok(back),
            Ok(Err(e)) => Err(self.verb_refused(&e)),
            Err(_) => {
                self.fate_unknown();
                Err(Answer::refused(
                    "unavailable",
                    format!(
                        "admin had not answered within {share:?}, so the door stopped waiting; the verb was sent, and its outcome is recorded at admin's answer"
                    ),
                ))
            }
        }
    }

    /// The listener's asker for this ask: the person, by the claimed
    /// session.
    fn asker(&self) -> Asker {
        Asker::hooks(&self.person, &self.session)
    }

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

    /// **`loops`** (Spec 2.17, 6.5 act d): the laid loops, by `read-loop`.
    pub(super) async fn loops(&self) -> Answer {
        let Some(admission) = self.door.seams.asker.admit_ask(&self.person) else {
            return self.verb_refused(&VerbError::Shed);
        };
        let (_admission, asked) = self
            .door
            .seams
            .asker
            .ask_under_by(
                admission,
                &self.asker(),
                &self.agent,
                Act::ListLoops,
                self.until(),
            )
            .await;
        let back = match asked {
            Ok(enqueued) => self.admin_waited(enqueued.loops_read()).await,
            Err(e) => Err(self.verb_refused(&e)),
        };
        match back {
            Ok(LoopsBack::Listed(loops)) => Answer::Loops { loops },
            Ok(LoopsBack::Refused(outcome)) => admin(&outcome, None),
            Err(answer) => answer,
        }
    }

    /// **`read_loop`** (Spec 2.17, 6.5 act d): one laid loop by its name, by
    /// `read-loop`.
    pub(super) async fn read_loop(&self, name: &str) -> Answer {
        let Ok(loop_name) = LoopName::new(name) else {
            return Answer::refused("malformed", super::LOOP_NAME_RULE);
        };
        let Some(admission) = self.door.seams.asker.admit_ask(&self.person) else {
            return self.verb_refused(&VerbError::Shed);
        };
        let (_admission, asked) = self
            .door
            .seams
            .asker
            .ask_under_by(
                admission,
                &self.asker(),
                &self.agent,
                Act::ReadNamedLoop(loop_name),
                self.until(),
            )
            .await;
        let back = match asked {
            Ok(enqueued) => self.admin_waited(enqueued.loop_read()).await,
            Err(e) => Err(self.verb_refused(&e)),
        };
        match back {
            Ok(LoopBack::Laid {
                sha256,
                laid,
                bytes,
                name: laid_name,
                max_decodes,
            }) => match String::from_utf8(bytes) {
                Ok(text) => Answer::Loop {
                    name: laid_name.unwrap_or_else(|| name.to_owned()),
                    sha256,
                    laid,
                    max_decodes,
                    text,
                },
                Err(_) => Answer::refused("unavailable", "the laid loop is not UTF-8"),
            },
            Ok(LoopBack::None) => {
                Answer::refused("not_found", crate::surfaces::cycle_loops::NO_SUCH_LOOP)
            }
            Ok(LoopBack::Refused(outcome)) => admin(&outcome, None),
            Err(answer) => answer,
        }
    }

    /// **`remove_loop`** (Spec 2.17, 6.5 act d): one laid loop removed by
    /// its name, by `remove-loop` and the ceiling; the answer is admin's
    /// object.
    pub(super) async fn remove_loop(&self, name: &str) -> Answer {
        let Ok(loop_name) = LoopName::new(name) else {
            return Answer::refused("malformed", super::LOOP_NAME_RULE);
        };
        let Some(admission) = self.door.seams.asker.admit_ask(&self.person) else {
            return self.verb_refused(&VerbError::Shed);
        };
        let (_admission, asked) = self
            .door
            .seams
            .asker
            .ask_under_by(
                admission,
                &self.asker(),
                &self.agent,
                Act::RemoveLoop(loop_name),
                self.until(),
            )
            .await;
        let back = match asked {
            Ok(enqueued) => self.admin_waited(enqueued.answer()).await,
            Err(e) => Err(self.verb_refused(&e)),
        };
        match back {
            Ok(outcome) => admin(&outcome, None),
            Err(answer) => answer,
        }
    }

    /// **`install_loop`** (Spec 2.17, 6.5 act d): the saved version named,
    /// installed by `name` at `cap` through the console's install, which
    /// enrolls no gate-con for a hooks asker (`Gate::NotFromHooks`), since a
    /// session mints no credential. `install-loop`
    /// is judged before the version is read, so a person whose roles do not
    /// carry it learns nothing of which versions are saved (#489).
    #[cfg(feature = "enrollment")]
    pub(super) async fn install_loop(&self, name: &str, cap: u64, version: &str) -> Answer {
        let store = &self.door.store;
        let granted = match self
            .prepared(store.verbs_on(&self.person, &self.agent))
            .await
        {
            Ok(granted) => granted,
            Err(answer) => return answer,
        };
        match granted {
            Ok(granted) if granted.contains("install-loop") => {}
            Ok(_) => {
                return Answer::refused(
                    "not_granted",
                    "the roles held on the agent do not carry install-loop",
                );
            }
            Err(e) => {
                tracing::error!("a hooks install_loop's grant could not be read: {e:#}");
                return super::door::unavailable();
            }
        }
        let saved = match self
            .prepared(store.loop_version(&self.agent, version))
            .await
        {
            Ok(read) => read,
            Err(answer) => return answer,
        };
        let saved = match saved {
            Ok(Some(saved)) => saved,
            Ok(None) => {
                return Answer::refused(
                    "not_found",
                    crate::surfaces::loop_install::NO_SUCH_VERSION,
                );
            }
            Err(e) => {
                tracing::error!("a hooks install_loop's version could not be read: {e:#}");
                return super::door::unavailable();
            }
        };
        let install = match crate::link::listener::LoopInstall::new(
            &saved.loop_id,
            &saved.sha256,
            saved.text.into_bytes(),
        )
        .and_then(|i| i.named(name, Some(cap)))
        {
            Ok(install) => install,
            Err(why) => {
                tracing::error!("a saved version is not installable: {why}");
                return super::door::unavailable();
            }
        };
        let Some(admission) = self.door.seams.asker.admit_ask(&self.person) else {
            return self.verb_refused(&VerbError::Shed);
        };
        let seams = &self.door.seams;
        let asker = self.asker();
        let (admission, asked) = seams
            .asker
            .ask_under_by(
                admission,
                &asker,
                &self.agent,
                Act::InstallLoop(install),
                self.until(),
            )
            .await;
        let outcome = match asked {
            Ok(enqueued) => self.admin_waited(enqueued.answer()).await,
            Err(e) => Err(self.verb_refused(&e)),
        };
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(answer) => return answer,
        };
        let installed = crate::link::gate_enrollment::Console {
            listener: &seams.asker,
            store,
            authority: &seams.authority,
            cfg: &seams.cfg,
        }
        .installed(admission, &asker, &self.agent, outcome)
        .await;
        admin(
            &installed.outcome,
            Some(crate::surfaces::loop_install::gate_said(&installed.gate)),
        )
    }

    /// Without the enrollment feature, no install is served here.
    #[cfg(not(feature = "enrollment"))]
    pub(super) async fn install_loop(&self, _name: &str, _cap: u64, _version: &str) -> Answer {
        Answer::refused("not_here", "this build serves no loop install")
    }
}

//! **A person's asks as the tests place them**, each admitted, asked and its
//! answer awaited without a bound. No page waits so: each asks through
//! [`Listener::ask_as_person`] or [`Listener::ask_under`] and waits its own
//! bound, so these stand with the tests.

use super::*;

impl Listener {
    /// A person's verb, admitted, asked, and its answer awaited without a
    /// bound.
    pub async fn verb_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        verb: &str,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::Verb(verb.to_owned()))
            .await?
            .answer()
            .await
    }

    /// **A person's install of a saved loop** (Spec 7.4, 2.13), admitted,
    /// asked through the same held ask as a verb, and admin's answer awaited
    /// without a bound: `install-loop` must be in the person's grants on the
    /// agent and in the connection's ceiling, and the connection must have
    /// stated `loop`.
    pub async fn install_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: LoopInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallLoop(install))
            .await?
            .answer()
            .await
    }

    /// **A person's read of the loop** (Spec 7.4, 2.13), on the same terms
    /// with `read-loop`, its answer awaited without a bound.
    pub async fn read_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<LoopBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(
            admission,
            asker,
            agent,
            Act::ReadNamedLoop(LoopName::new("default").unwrap()),
        )
        .await?
        .loop_read()
        .await
    }

    /// **A person's read of one loop by name** (Spec 7.12, 2.13), on the
    /// same terms as [`Listener::read_loop_for_person`], the connection
    /// having stated `named`; its laid loop names the loop asked.
    pub async fn read_named_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
    ) -> Result<LoopBack, VerbError> {
        let name = LoopName::new(name).map_err(VerbError::Server)?;
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ReadNamedLoop(name))
            .await?
            .loop_read()
            .await
    }

    /// **A person's list of the laid loops** (Spec 7.12, 2.13), under
    /// `read-loop`'s grant, the connection having stated `named`; its
    /// answer awaited without a bound.
    pub async fn list_loops_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<LoopsBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ListLoops)
            .await?
            .loops_read()
            .await
    }

    /// **A person's removal of one laid loop** (Spec 7.12, 2.13), on the
    /// same terms with `remove-loop`, the connection having stated `named`;
    /// beside its first record stands the name. admin's answer is awaited
    /// without a bound.
    pub async fn remove_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
    ) -> Result<VerbOutcome, VerbError> {
        let name = LoopName::new(name).map_err(VerbError::Server)?;
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::RemoveLoop(name, None))
            .await?
            .answer()
            .await
    }

    /// **A person's set of a channel's conversation** (Spec 7.12, 2.13), on
    /// the same terms with `set-conversation`, the connection having stated
    /// `conversation`; beside its first record stand the channel and the
    /// conversation. admin's answer is awaited without a bound.
    pub async fn set_conversation_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        set: ConversationSet,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::SetConversation(set))
            .await?
            .answer()
            .await
    }

    /// **A person's install of the tables alone** (Spec 7.12, 2.13), on the
    /// same terms with `install-tables`, the connection having stated
    /// `hold`; beside its first record stand the version laid, each table
    /// and each row sent, never a value. admin's answer is awaited without
    /// a bound. At an answer of exit 0, which the door has checked names a
    /// save point, the connection that took it keeps the save point in its
    /// `ok` outcome's own transaction, before this wait is answered and
    /// whether or not it still waits (#472).
    pub async fn install_tables_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: TablesInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallTables(install))
            .await?
            .answer()
            .await
    }

    /// **A person's install of the agent's system prompt** (Spec 7.5, 2.13),
    /// admitted, asked through the same held ask as a verb, and admin's
    /// answer awaited without a bound: `seed` must be in the person's grants
    /// on the agent and in the connection's ceiling, and the connection must
    /// have stated `prompt`. Beside its first record stands the prompt's
    /// digest and length, never its text.
    pub async fn install_prompt_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: PromptInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallPrompt(install))
            .await?
            .answer()
            .await
    }

    /// **A person's read of the prompt** (Spec 7.5, 2.13), on the same terms
    /// with `read-prompt`, its answer awaited without a bound.
    pub async fn read_prompt_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<PromptBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ReadPrompt)
            .await?
            .prompt_read()
            .await
    }

    /// **A person's naming of the save point the next load restores** (Spec
    /// 7.5, 2.13), on the same terms with `restore`, the connection having
    /// stated `prompt`; beside its first record stands the save point named.
    /// admin's answer is awaited without a bound.
    pub async fn restore_named_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: SaveName,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::RestoreNamed(name))
            .await?
            .answer()
            .await
    }

    /// **A person's answer to a held turn** (the operator contract's section
    /// 8.17, 2.13), on the same terms with the answer's line, `release-turn`
    /// or `refuse-turn`, the connection having stated `hold`; beside its
    /// first record stand the line, the run and the turn. admin's answer is
    /// awaited without a bound. A refusal at exit 1 (`not_held`,
    /// `unanswered` and the others) is the outcome as it came, `failed`.
    /// The ask is a press of its own ([`crate::link::hold::Holds::press`]).
    pub async fn held_turn_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        held: HeldTurnAnswer,
    ) -> Result<VerbOutcome, VerbError> {
        let press = self.inner.holds.press(agent, held.run(), held.turn());
        self.held_turn_of_press(asker, agent, held, press).await
    }

    /// **A person's turn** (Spec 7.1, 2.13), admitted, placed through the
    /// same held ask as a verb, and its close awaited without a bound. **No
    /// deadline on the close**: the gate serializes turns and a queued turn
    /// legitimately waits; a connector that drops with the turn in flight
    /// answers it `Unanswered`, its outcome unknown.
    pub async fn turn_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        text: &str,
    ) -> Result<GateClose, TurnError> {
        let admission = self
            .admit_ask(&asker.person_id)
            .ok_or(TurnError::Refused(VerbError::Shed))?;
        match self
            .ask_as_person(admission, asker, agent, Act::Turn(TurnText::new(text)))
            .await
        {
            Ok(enqueued) => enqueued.close().await,
            Err(VerbError::NotConnected) => Err(TurnError::NotConnected),
            Err(refused) => Err(TurnError::Refused(refused)),
        }
    }

    /// **Wait until admin-con has taken every ask that was sent before**: it
    /// takes its frames in their order, and answers a verb outside its own
    /// ceiling as it takes it, whatever verb runs. The server never sends one.
    pub async fn all_taken_by_admin_con(&self, agent: &AgentId) {
        let verb = "no-such-line".to_owned();
        let principal = Principal::Server;
        let frame = |id| ToClient::Verb {
            id,
            verb,
            principal,
        };
        let by = audit::Principal::Server;
        let asked = self.inner.enqueue(
            agent,
            "no-such-line",
            by,
            |_| Ok(()),
            frame,
            Expect::Nothing,
        );
        let Ok(asked) = asked.await else {
            panic!("the later verb was not sent");
        };
        let bound = Duration::from_secs(20);
        let answer = tokio::time::timeout(bound, asked.reply).await;
        match answer.expect("the later verb is answered") {
            Ok(FromClient::Verb {
                error: Some(fault), ..
            }) => assert_eq!(fault.kind, VerbFault::OUTSIDE_CEILING),
            other => panic!("expected outside_ceiling, got {other:?}"),
        }
    }
}

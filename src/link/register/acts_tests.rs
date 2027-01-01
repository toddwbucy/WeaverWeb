//! **The register's acts on a connection of their own**, as the tests make
//! them. The host and the admin's pages write each beside its audit record.

use super::*;

impl Store {
    /// **Register an agent** (Spec 8, 2.12): write the row with both
    /// fingerprints. A live row for the same box and name is retired in the
    /// same transaction, its credentials revoked and the running listener
    /// told, which is what the partial unique index forces. Answers the new
    /// identity and the fingerprints retired.
    pub async fn register_agent(
        &self,
        r#box: &str,
        name: &str,
        author: Option<&str>,
        gate_fingerprint: &str,
        admin_fingerprint: &str,
        authority: &str,
    ) -> anyhow::Result<(AgentId, Vec<String>)> {
        let mut conn = self.pool.acquire().await?;
        let id = Self::mint_agent_id_on(&mut conn).await?;
        Self::register_agent_on(
            &mut conn,
            &id,
            r#box,
            name,
            author,
            gate_fingerprint,
            admin_fingerprint,
            authority,
            None,
        )
        .await
    }

    /// **Revoke one credential** (Spec 8): an authored edit under section
    /// 3.2, refusing on a stale version, and the running listener told so
    /// the live connection closes in this act. The plane's link state reads
    /// disconnected with this act's date.
    pub async fn revoke_credential(
        &self,
        agent: &Agent,
        plane: Plane,
        author: Option<&str>,
    ) -> anyhow::Result<String> {
        self.revoke_credential_in(agent, plane, author, None).await
    }

    /// **Rotate both credentials** (Spec 8): new fingerprints, both live,
    /// both planes dropped until a person has placed the new config,
    /// the old two revoked and the listener told. Answers the fingerprints
    /// retired.
    pub async fn rotate_credentials(
        &self,
        agent: &Agent,
        author: Option<&str>,
        gate_fingerprint: &str,
        admin_fingerprint: &str,
        authority: &str,
    ) -> anyhow::Result<Vec<String>> {
        let mut conn = self.pool.acquire().await?;
        Self::rotate_credentials_on(
            &mut conn,
            agent,
            author,
            gate_fingerprint,
            admin_fingerprint,
            authority,
        )
        .await
    }
}

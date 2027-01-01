//! **The host's identity commands** (Spec 2.13, `docs/project/design-2026-10-07-iam.md`
//! sections 7 and 8), subcommands of the `weaver-web` binary beside the
//! register verbs: `person bootstrap`, `person token`, `person reset`,
//! `person sign-in-token`, `person end-sessions`, `grant add`, `grant remove` and `role set`.
//! The host is the principal
//! that is not a person, authorized by access to the server's host and the
//! store rather than by grants, which is how the first admin comes to exist
//! and how a lone admin comes to hold a role on an agent.
//!
//! **Each command follows the register verbs' shape**: it reads and decides
//! what it can without writing, writes its audit record as the host's with
//! its `--author` claim **before any mutation**, does nothing where that
//! record cannot be written, then acts in one transaction **under the
//! identity exclusion**, re-checking there what a concurrent write could
//! change, and writes the outcome naming the first record. Each answers one
//! JSON object with the exit status agreeing.
//!
//! **A token is printed once**, in the answer of the command that issued it,
//! and kept by the store only as its digest.

use crate::config::{ServerConfig, SignInMethod};
use crate::link::verbs::{Answer, first_record, refused, with_landed_outcome};
use crate::store::Store;
use crate::store::audit::Target;
use crate::store::commit::commit_with_outcome;
use crate::store::identity::{
    self, IssuedToken, Person, SIGN_IN_TOKEN_MAX_MINUTES, SIGN_IN_TOKEN_MINUTES, Supersedes,
    TOKEN_LIFETIME_MAX_HOURS, VOCABULARY,
};
use serde_json::json;

/// The lifetime a command issues its token with: the one given, or the
/// config's; refused at 0 or past seven days before anything is written.
fn lifetime(cfg: &ServerConfig, hours: Option<u32>) -> Result<u32, String> {
    let hours = hours.unwrap_or(cfg.enrollment_token_hours);
    if hours == 0 || hours > TOKEN_LIFETIME_MAX_HOURS {
        return Err(format!(
            "an enrollment token lives between 1 and {TOKEN_LIFETIME_MAX_HOURS} hours (seven days), not {hours}"
        ));
    }
    Ok(hours)
}

fn token_answer(token: &IssuedToken) -> serde_json::Value {
    json!({ "token": token.value, "expires_at": token.expires_at.to_rfc3339() })
}

/// The person `spec` names, or the command's refusal.
async fn person(store: &Store, verb: &str, spec: &str) -> Result<Person, Answer> {
    match store.person(spec).await {
        Ok(Some(person)) => Ok(person),
        Ok(None) => Err(refused(verb, format!("no person {spec}"))),
        Err(e) => Err(refused(verb, format!("{e:#}"))),
    }
}

/// `person bootstrap <name>`: **a person, their server-wide admin grant and
/// an enrollment token, in one transaction** (Spec 2.13). The host can
/// always bootstrap an admin, so a store that already has admins takes one
/// more. The token is printed once.
pub async fn bootstrap(
    store: &Store,
    cfg: &ServerConfig,
    name: &str,
    hours: Option<u32>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "person bootstrap";
    let name = match identity::given_name(name) {
        Ok(name) => name,
        Err(why) => return refused(VERB, why),
    };
    let hours = match lifetime(cfg, hours) {
        Ok(hours) => hours,
        Err(why) => return refused(VERB, why),
    };
    let (person_id, grant_id) = match (store.mint_key("pe").await, store.mint_key("gr").await) {
        (Ok(p), Ok(g)) => (p, g),
        (Err(e), _) | (_, Err(e)) => return refused(VERB, format!("{e:#}")),
    };
    let first = match first_record(store, VERB, author, Target::Person(&person_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        if identity::name_taken(&mut tx, &identity::name_key(&name)).await? {
            anyhow::bail!(
                "a person whose name is {name} in its canonical form stands; names are one where they differ only by case, width or composition"
            );
        }
        identity::insert_person(&mut tx, &person_id, &name, author).await?;
        identity::insert_grant(&mut tx, &grant_id, &person_id, "admin", None, author).await?;
        let token = identity::issue_token(&mut tx, &person_id, hours, Supersedes::Issue).await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(token)
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(token) => {
            let mut value = json!({
                "verb": VERB, "ok": true, "person": person_id, "name": name, "grant": grant_id,
            });
            value
                .as_object_mut()
                .unwrap()
                .extend(token_answer(&token).as_object().unwrap().clone());
            Answer { value, ok: true }
        }
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// **A disabled person is issued nothing** (Spec 2.13): read in the write's
/// own transaction, under the exclusion, by every command that issues a
/// token.
async fn still_enabled(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    person: &str,
) -> anyhow::Result<()> {
    let enabled: bool = sqlx::query_scalar("SELECT enabled FROM person WHERE person_id = $1")
        .bind(person)
        .fetch_one(&mut **tx)
        .await?;
    if !enabled {
        anyhow::bail!("{person} is disabled, and a disabled person is issued nothing");
    }
    Ok(())
}

/// `person token <person>`: **an enrollment token for a person holding no
/// passkey**, refused otherwise, since a token never replaces a credential
/// (Spec 2.13). The person's earlier live token ends.
pub async fn token(
    store: &Store,
    cfg: &ServerConfig,
    spec: &str,
    hours: Option<u32>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "person token";
    let hours = match lifetime(cfg, hours) {
        Ok(hours) => hours,
        Err(why) => return refused(VERB, why),
    };
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let first = match first_record(store, VERB, author, Target::Person(&person.person_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        still_enabled(&mut tx, &person.person_id).await?;
        if identity::holds_passkey(&mut tx, &person.person_id).await? {
            anyhow::bail!(
                "{} holds a passkey, and a token never replaces a credential; the host reset clears them first",
                person.person_id
            );
        }
        let token =
            identity::issue_token(&mut tx, &person.person_id, hours, Supersedes::Issue).await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(token)
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(token) => {
            let mut value = json!({ "verb": VERB, "ok": true, "person": person.person_id });
            value
                .as_object_mut()
                .unwrap()
                .extend(token_answer(&token).as_object().unwrap().clone());
            Answer { value, ok: true }
        }
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// `person sign-in-token <person>`: **a sign-in token for a named enabled
/// person** (Spec 2.13, the operator's ruling of 2026-11-10), holding
/// passkeys or not, printed once. **Refused before any record where the
/// config's `sign_in` does not name `token`**, so a server configured as
/// before issues none. The host alone issues one: an admin able to would
/// sign in as anyone. The person's earlier live sign-in token ends, and so
/// does their live enrollment token, which an admin may have issued.
pub async fn sign_in_token(
    store: &Store,
    cfg: &ServerConfig,
    spec: &str,
    minutes: Option<u32>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "person sign-in-token";
    if !cfg.signs_in_by(SignInMethod::Token) {
        return refused(
            VERB,
            "this server's config does not admit the sign-in token: its sign_in does not name token",
        );
    }
    let minutes = minutes.unwrap_or(SIGN_IN_TOKEN_MINUTES);
    if minutes == 0 || minutes > SIGN_IN_TOKEN_MAX_MINUTES {
        return refused(
            VERB,
            format!(
                "a sign-in token lives between 1 and {SIGN_IN_TOKEN_MAX_MINUTES} minutes, not {minutes}"
            ),
        );
    }
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let first = match first_record(store, VERB, author, Target::Person(&person.person_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        still_enabled(&mut tx, &person.person_id).await?;
        // **The person's live enrollment token is revoked** (Spec 2.13), so
        // one an admin issued before cannot enroll their authenticator onto
        // a person who now signs in by token.
        sqlx::query(
            "UPDATE enrollment_token SET ended_at = clock_timestamp(), ended = 'revoked' \
             WHERE person_id = $1 AND ended_at IS NULL",
        )
        .bind(&person.person_id)
        .execute(&mut *tx)
        .await?;
        let token = identity::issue_sign_in_token(&mut tx, &person.person_id, minutes).await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(token)
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(token) => {
            let mut value = json!({
                "verb": VERB, "ok": true, "person": person.person_id, "name": person.name,
            });
            value
                .as_object_mut()
                .unwrap()
                .extend(token_answer(&token).as_object().unwrap().clone());
            Answer { value, ok: true }
        }
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// `person reset <person>`: **the person's passkeys cleared and a token
/// issued, in one write** (design section 7), and every open session of the
/// person ended in it, one a sign-in token opened too (Spec 2.8).
pub async fn reset(
    store: &Store,
    cfg: &ServerConfig,
    spec: &str,
    hours: Option<u32>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "person reset";
    let hours = match lifetime(cfg, hours) {
        Ok(hours) => hours,
        Err(why) => return refused(VERB, why),
    };
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let first = match first_record(store, VERB, author, Target::Person(&person.person_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        still_enabled(&mut tx, &person.person_id).await?;
        // **The sessions first**: their end takes the person's row and then
        // the passkeys go, the order an opening takes the two in.
        let ended = identity::end_sessions(&mut tx, &person.person_id).await?;
        let cleared = identity::clear_passkeys(&mut tx, &person.person_id).await?;
        // **A sign-in token printed before the reset signs in after it no
        // more** (Spec 2.13).
        identity::end_sign_in_token(&mut tx, &person.person_id, "reset").await?;
        let token =
            identity::issue_token(&mut tx, &person.person_id, hours, Supersedes::Reset).await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok((cleared, ended, token))
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok((cleared, ended, token)) => {
            let mut value = json!({
                "verb": VERB, "ok": true, "person": person.person_id, "passkeys_cleared": cleared,
                "sessions_ended": ended,
            });
            value
                .as_object_mut()
                .unwrap()
                .extend(token_answer(&token).as_object().unwrap().clone());
            Answer { value, ok: true }
        }
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// `person end-sessions <person>`: **every open session of the person ended,
/// in one write** (Spec 2.8), whatever opened it, and how many there were.
/// It changes no passkey, token or grant of theirs, and they sign in again.
pub async fn end_sessions(store: &Store, spec: &str, author: Option<&str>) -> Answer {
    const VERB: &str = "person end-sessions";
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let first = match first_record(store, VERB, author, Target::Person(&person.person_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        let ended = identity::end_sessions(&mut tx, &person.person_id).await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(ended)
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(ended) => Answer {
            value: json!({
                "verb": VERB, "ok": true, "person": person.person_id, "name": person.name,
                "sessions_ended": ended,
            }),
            ok: true,
        },
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// The role and agent a grant names, checked against each other: `admin`
/// server-wide and with no agent, every other role on one agent of the
/// register.
async fn grant_scope(
    store: &Store,
    verb: &str,
    role: &str,
    agent: Option<&str>,
) -> Result<Option<String>, Answer> {
    let role = match store.role(role).await {
        Ok(Some(role)) => role,
        Ok(None) => return Err(refused(verb, format!("no role {role}"))),
        Err(e) => return Err(refused(verb, format!("{e:#}"))),
    };
    match (role.scope.as_str(), agent) {
        ("server", None) => Ok(None),
        ("server", Some(_)) => Err(refused(
            verb,
            format!("{} is server-wide and names no agent", role.name),
        )),
        (_, None) => Err(refused(
            verb,
            format!(
                "{} is a role on an agent; name the agent with --agent",
                role.name
            ),
        )),
        (_, Some(spec)) => match store.resolve_agent(spec).await {
            Ok(agent) => Ok(Some(agent.agent_id.as_str().to_owned())),
            Err(e) => Err(refused(verb, format!("{e:#}"))),
        },
    }
}

/// `grant add <person> <role> [--agent <agent>]`: **a grant written by the
/// host** (design section 8), which is how a server's only admin comes to
/// hold a role on an agent: no person writes a grant on themselves, and the
/// host is not a person.
pub async fn grant_add(
    store: &Store,
    spec: &str,
    role: &str,
    agent: Option<&str>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "grant add";
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let agent = match grant_scope(store, VERB, role, agent).await {
        Ok(agent) => agent,
        Err(refusal) => return refusal,
    };
    let grant_id = match store.mint_key("gr").await {
        Ok(id) => id,
        Err(e) => return refused(VERB, format!("{e:#}")),
    };
    let first = match first_record(store, VERB, author, Target::Grant(&grant_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        let held: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND role = $2 \
             AND agent_id IS NOT DISTINCT FROM $3 AND revoked_at IS NULL)",
        )
        .bind(&person.person_id)
        .bind(role)
        .bind(agent.as_deref())
        .fetch_one(&mut *tx)
        .await?;
        if held {
            anyhow::bail!("{} already holds {role} there", person.person_id);
        }
        identity::insert_grant(
            &mut tx,
            &grant_id,
            &person.person_id,
            role,
            agent.as_deref(),
            author,
        )
        .await?;
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(())
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(()) => Answer {
            value: json!({
                "verb": VERB, "ok": true, "grant": grant_id, "person": person.person_id,
                "role": role, "agent": agent,
            }),
            ok: true,
        },
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

// A test's hold on `grant remove` of one named grant, between the
// last-admin count and the revocation, so two removals can be staged against
// each other; keyed by the grant so no other test's removal takes it.
#[cfg(test)]
pub(crate) type Hold = (
    String,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<tokio::sync::Notify>,
);
#[cfg(test)]
pub(crate) static REMOVE_HOLD: std::sync::Mutex<Option<Hold>> = std::sync::Mutex::new(None);

/// `grant remove <person> <role> [--agent <agent>]`: **a grant revoked by the
/// host**. **The last-admin rule binds the host too**: revoking the grant
/// that would leave no enabled person holding a live admin grant is
/// refused, counted under the exclusion so two removals cannot both pass.
pub async fn grant_remove(
    store: &Store,
    spec: &str,
    role: &str,
    agent: Option<&str>,
    author: Option<&str>,
) -> Answer {
    const VERB: &str = "grant remove";
    let person = match person(store, VERB, spec).await {
        Ok(person) => person,
        Err(refusal) => return refusal,
    };
    let agent = match grant_scope(store, VERB, role, agent).await {
        Ok(agent) => agent,
        Err(refusal) => return refusal,
    };
    let (grant_id, version) = match store
        .live_grant(&person.person_id, role, agent.as_deref())
        .await
    {
        Ok(Some(live)) => live,
        Ok(None) => {
            return refused(
                VERB,
                format!("{} holds no live {role} there", person.person_id),
            );
        }
        Err(e) => return refused(VERB, format!("{e:#}")),
    };
    let first = match first_record(store, VERB, author, Target::Grant(&grant_id)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        if !identity::grant_is_live(&mut tx, &grant_id).await? {
            anyhow::bail!("{grant_id} was revoked meanwhile");
        }
        if role == "admin" && identity::admins_remaining_without(&mut tx, &grant_id).await? == 0 {
            anyhow::bail!(
                "{grant_id} is the last enabled admin's grant, and at least one enabled admin remains"
            );
        }
        #[cfg(test)]
        {
            let hold = {
                let mut slot = REMOVE_HOLD.lock().unwrap();
                match slot.as_ref() {
                    Some((grant, ..)) if *grant == grant_id => slot.take(),
                    _ => None,
                }
            };
            if let Some((_, locked, release)) = hold {
                locked.notify_one();
                release.notified().await;
            }
        }
        // **At the version read** (Spec 3.2). The re-check above already
        // refuses a grant another removal revoked meanwhile, every write of a
        // grant holding the exclusion; the version holds the authored-row
        // rule all the same, for any write of a grant to come.
        if !identity::revoke_grant(&mut tx, &grant_id, author, version).await? {
            anyhow::bail!("{grant_id} was written since it was read at version {version}: a stale edit");
        }
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(())
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(()) => Answer {
            value: json!({ "verb": VERB, "ok": true, "grant": grant_id, "person": person.person_id }),
            ok: true,
        },
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

// A test's hold on `role set`, after the role's version is read and before
// the write, keyed by the author claim so no other test's write takes it.
#[cfg(test)]
pub(crate) static ROLE_SET_HOLD: std::sync::Mutex<Option<Hold>> = std::sync::Mutex::new(None);

/// `role set <role> [<verb>...]`: **a per-agent role's verbs, written by the
/// host** (design section 8), within the vocabulary of Spec 7.2 plus
/// `turn`. `admin` is fixed by the store and refused.
pub async fn role_set(store: &Store, role: &str, verbs: &[String], author: Option<&str>) -> Answer {
    const VERB: &str = "role set";
    if role == "admin" {
        return refused(
            VERB,
            "admin is fixed by the store and carries no agent verb; nothing writes it",
        );
    }
    let mut set: Vec<String> = Vec::new();
    for verb in verbs {
        if !VOCABULARY.contains(&verb.as_str()) {
            return refused(
                VERB,
                format!(
                    "{verb} is not in the vocabulary ({})",
                    VOCABULARY.join(", ")
                ),
            );
        }
        if !set.contains(verb) {
            set.push(verb.clone());
        }
    }
    let version = match store.role(role).await {
        Ok(Some(read)) => read.version,
        Ok(None) => return refused(VERB, format!("no role {role}")),
        Err(e) => return refused(VERB, format!("{e:#}")),
    };
    #[cfg(test)]
    {
        let hold = {
            let mut slot = ROLE_SET_HOLD.lock().unwrap();
            match slot.as_ref() {
                Some((claim, ..)) if Some(claim.as_str()) == author => slot.take(),
                _ => None,
            }
        };
        if let Some((_, read, release)) = hold {
            read.notify_one();
            release.notified().await;
        }
    }
    let first = match first_record(store, VERB, author, Target::Role(role)).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        let mut tx = store.identity_transaction().await?;
        // **At the version read** (Spec 3.2): a role another write moved since
        // is refused as a stale edit rather than overwritten.
        if !identity::set_role_verbs(&mut tx, role, &set, author, version).await? {
            anyhow::bail!(
                "{role} was written since it was read at version {version}: a stale edit"
            );
        }
        commit_with_outcome(tx, VERB, store, &first).await?;
        anyhow::Ok(())
    }
    .await;
    let unknown = crate::store::commit::outcome_unknown(&answer);
    let answer = match answer {
        Ok(()) => Answer {
            value: json!({ "verb": VERB, "ok": true, "role": role, "verbs": set }),
            ok: true,
        },
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

//! conforms: web-every-wire-has-a-number-never-reused
//! conforms: web-a-wire-joins-the-ends-its-kind-admits
//!
//! **Migration `0063` runs over a store holding wires** (Spec 6.3, the board
//! as the harness, child 3): a database migrated to `0062` alone, holding two
//! agents' wires laid as `0059` held them, interleaved, one removed, then the
//! rest run. Each wire is numbered in the order of `seq` within its agent,
//! the removed one included; no row of `loop_wire` changes; the widened end
//! checks admit the fixed pieces' ends and still refuse an end of no shape.

use crate::store::read::tests::fresh_store_to;

/// An agent laid at `0062`, its two credentials and authorities by `n`.
async fn agent(pool: &sqlx::PgPool, n: u8) -> String {
    let id = format!("ag-{n:016x}");
    let hex = |k: u8| format!("{:064x}", u64::from(n) * 16 + u64::from(k));
    sqlx::query(
        "INSERT INTO agent (agent_id, name, box, gate_fingerprint, admin_fingerprint, \
         gate_authority, admin_authority) VALUES ($1, $2, 'b', $3, $4, $5, $5)",
    )
    .bind(&id)
    .bind(format!("a{n}"))
    .bind(hex(1))
    .bind(hex(2))
    .bind(hex(3))
    .execute(pool)
    .await
    .unwrap();
    id
}

/// A wire laid at `0062`, its identity by `n`.
async fn wire(
    pool: &sqlx::PgPool,
    n: u8,
    agent: &str,
    from: &str,
    to: &str,
    person: &str,
) -> String {
    let id = format!("bw-{n:016x}");
    sqlx::query(
        "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, saved_by) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&id)
    .bind(agent)
    .bind(from)
    .bind(to)
    .bind(person)
    .execute(pool)
    .await
    .unwrap();
    id
}

/// **`0063` numbers every wire saved before it by `seq` within its agent,
/// removed ones included, and changes no wire** (Spec 6.3): at `0062`, two
/// agents' wires interleaved and one of the first agent's removed; the rest
/// run; the first agent's wires are 1, 2, 3 in the order laid, the removed
/// one keeping 2, the second agent's 1 and 2; `loop_wire` holds the same
/// rows; a call, the tee's wire and a read are then admitted by the
/// widened checks, and a dashed port's end, a call's port as a from-end
/// and turn in as a to-end refused. The checks hold the ends' shapes; the
/// pairs a kind admits, and `spu` and `harness`, which fit a name's shape,
/// are `store::loop_diagram`'s to refuse.
///
/// Perturbations: number by the wire's identity rather than `seq`, and the
/// first agent's numbers do not follow the order laid; leave out removed
/// wires, and the removed one has no number.
#[tokio::test]
async fn migration_0063_numbers_the_wires_already_drawn() {
    let Some(fresh) = fresh_store_to(Some(62)).await else {
        return;
    };
    let pool = &fresh.store.pool;
    let person = "pe-0000000000000001";
    sqlx::query("INSERT INTO person (person_id, name, name_key) VALUES ($1, 'ada', 'ada')")
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
    let karl = agent(pool, 1).await;
    let lena = agent(pool, 2).await;
    // Laid out of their identities' order, so `seq` alone gives the order.
    let k1 = wire(pool, 9, &karl, "turn-in", "check_room", person).await;
    let l1 = wire(pool, 8, &lena, "turn-in", "greet", person).await;
    let k2 = wire(pool, 7, &karl, "check_room", "put_turn", person).await;
    let l2 = wire(pool, 6, &lena, "greet", "turn-ends", person).await;
    let k3 = wire(pool, 5, &karl, "put_turn", "turn-ends", person).await;
    sqlx::query(
        "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
         VALUES ('br-0000000000000001', $1, 'wire', $2, 'removed', $3)",
    )
    .bind(&karl)
    .bind(&k2)
    .bind(person)
    .execute(pool)
    .await
    .unwrap();
    let rows = || async {
        sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT wire_id, agent_id, from_end, to_end FROM loop_wire ORDER BY seq",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    };
    let before = rows().await;

    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .expect("0063 and the rest run over the wires");

    assert_eq!(rows().await, before, "no wire changes");
    let numbers: Vec<(String, String, i32, Option<i32>)> = sqlx::query_as(
        "SELECT agent_id, wire_id, number, replaced FROM loop_wire_number \
         ORDER BY agent_id, number",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        numbers,
        [
            (karl.clone(), k1, 1, None),
            (karl.clone(), k2, 2, None),
            (karl.clone(), k3, 3, None),
            (lena.clone(), l1, 1, None),
            (lena, l2, 2, None),
        ]
    );
    wire(pool, 10, &karl, "check_room", "spu.decoder", person).await;
    wire(pool, 11, &karl, "tee", "state", person).await;
    wire(pool, 12, &karl, "state", "check_room", person).await;
    for (from, to) in [
        ("check_room", "spu.adapter"),
        ("spu.decoder", "check_room"),
        ("tee", "turn-in"),
    ] {
        let refused = sqlx::query(
            "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, saved_by) \
             VALUES ('bw-00000000000000ff', $1, $2, $3, $4)",
        )
        .bind(&karl)
        .bind(from)
        .bind(to)
        .bind(person)
        .execute(pool)
        .await;
        assert!(refused.is_err(), "{from} to {to}");
    }
}

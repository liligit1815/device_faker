use device_faker_host_tests::foreground_snapshot::{UidState, UidStates, parse};
fn record(uid: &str, state: i32, seq: i64) -> String {
    format!(
        "    UID {uid}: UidRecord{{abc {uid} TOP seq({seq},1)}}\n      curProcState={state} curCapability=----\n      proc=ProcessRecord{{ignored}}\n"
    )
}
#[test]
fn complete_snapshot_preserves_all_top_users_and_isolated_uid_formats() {
    let text = format!(
        "ignored\n  UID states:\n{}{}{}{}{}{}\n  UID validation:\n",
        record("1000", 0, 10),
        record("u0a7", 2, 11),
        record("u10a7", 2, 12),
        record("u10s1000", 0, 13),
        record("u0ai9000", 10, 14),
        record("u0i3", 10, 15)
    );
    let parsed = parse(&text).unwrap();
    assert_eq!(parsed.len(), 6);
    assert!(parsed[&10007].top && parsed[&1010007].top);
    assert_eq!(parsed[&99000].seq, 14);
    assert_eq!(parsed[&99003].seq, 15);
    assert!(!parsed[&1001000].top);
}
#[test]
fn malformed_or_truncated_snapshots_cannot_enable_global_profiles() {
    let valid = format!(
        "  UID states:\n{}\n  UID validation:\n",
        record("u0a7", 2, 11)
    );
    for invalid in [
        valid.replace("  UID validation:\n", ""),
        valid.replace("curProcState=2", "renamedState=2"),
        valid.replace("seq(11,1)", "seq(bad,1)"),
        valid.replace("u0a7", "u2147483647a7"),
        valid.replace("curProcState=2", "curProcState=99"),
        valid.replace("  UID states:", "unknown section"),
        valid.replace("proc=ProcessRecord{ignored}", "unrecognized UID record"),
        format!(
            "  UID states:\n{}{}\n  UID validation:\n",
            record("u0a7", 2, 11),
            record("u0a7", 10, 12)
        ),
    ] {
        assert!(parse(&invalid).is_err(), "accepted {invalid}");
    }
}
#[test]
fn bootstrap_merges_queued_events_and_ignores_stale_updates() {
    let mut states = UidStates::default();
    states.update(
        10001,
        UidState {
            seq: 12,
            top: false,
        },
    );
    states.update(10002, UidState { seq: 4, top: false });
    states.gone(10003);
    assert!(!states.seeded);
    states
        .seed(
            [
                (10001, UidState { seq: 10, top: true }),
                (10002, UidState { seq: 8, top: true }),
            ]
            .into(),
        )
        .unwrap();
    assert!(states.seeded);
    assert_eq!(states.top(), vec![10002]);
    states.update(10001, UidState { seq: 11, top: true });
    states.update(10002, UidState { seq: 6, top: false });
    assert_eq!(states.top(), vec![10002]);
    states.gone(10002);
    assert!(states.top().is_empty());
    states.update(10002, UidState { seq: 8, top: true });
    assert!(states.top().is_empty());
    states.update(10002, UidState { seq: 20, top: true });
    assert_eq!(states.top(), vec![10002]);
}

#[test]
fn ambiguous_gone_during_bootstrap_requires_a_new_snapshot() {
    let mut states = UidStates::default();
    states.gone(10001);
    assert!(
        states
            .seed([(10001, UidState { seq: 12, top: true })].into())
            .is_err()
    );
    assert!(!states.seeded);
}

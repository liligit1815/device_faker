use device_faker_host_tests::{
    build_values, config::Config, foreground_identity::*, framing::*, session_policy::*,
};
use std::collections::HashMap;
use std::io::{self, Cursor, Read};

fn properties(body: &str) -> HashMap<String, String> {
    let config = Config::from_toml(&format!("[[apps]]\npackage = 'test.app'\n{body}")).unwrap();
    let merged = config.get_merged_config("test.app").unwrap();
    Config::build_merged_property_map_with_explicit(&merged).0
}

#[test]
fn property_only_session_does_not_read_or_reset_existing_density() {
    let backup =
        DensityBackup::capture::<()>(None, || panic!("density must not be queried")).unwrap();
    backup
        .restore::<()>(|_| panic!("density must not be changed"))
        .unwrap();
}

#[test]
fn density_session_restores_existing_user_override() {
    let backup = DensityBackup::capture::<()>(Some(320), || Ok(Some(473))).unwrap();
    let mut current = Some(320);
    backup
        .restore::<()>(|original| {
            current = original;
            Ok(())
        })
        .unwrap();
    assert_eq!(current, Some(473));
}

#[test]
fn density_session_resets_only_if_originally_unset() {
    let backup = DensityBackup::capture::<()>(Some(320), || Ok(None)).unwrap();
    let mut writes = Vec::new();
    backup
        .restore::<()>(|original| {
            writes.push(original);
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [None]);
}

#[test]
fn failed_density_capture_cannot_become_a_reset_instruction() {
    assert_eq!(
        DensityBackup::capture(Some(320), || Err::<Option<u32>, _>("query failed")),
        Err("query failed")
    );
}

#[test]
fn failed_restore_retains_the_original_for_retry() {
    let backup = DensityBackup::Managed(Some(473));
    assert!(backup.restore(|_| Err::<(), _>("wm failed")).is_err());
    let mut restored = None;
    backup
        .restore::<()>(|original| {
            restored = original;
            Ok(())
        })
        .unwrap();
    assert_eq!(restored, Some(473));
}

#[test]
fn same_dpi_does_not_hide_property_changes() {
    let a = SessionSpec::new(
        HashMap::from([("ro.product.model".into(), "A".into())]),
        vec![],
        None,
    );
    let b = SessionSpec::new(
        HashMap::from([("ro.product.model".into(), "B".into())]),
        vec![],
        None,
    );
    assert_ne!(a, b);
}

#[test]
fn deletion_changes_are_distinct_but_order_is_not() {
    let a = SessionSpec::new(HashMap::new(), vec!["a".into(), "b".into()], Some(320));
    let same = SessionSpec::new(
        HashMap::new(),
        vec!["b".into(), "a".into(), "a".into()],
        Some(320),
    );
    let different = SessionSpec::new(HashMap::new(), vec!["a".into()], Some(320));
    assert_eq!(a, same);
    assert_ne!(a, different);
}

#[test]
fn custom_model_is_the_single_java_and_native_value() {
    let map = properties("model = 'A'\n[apps.custom_props]\n'ro.product.model' = 'B'");
    let (_, key) = build_values::BUILD_STRINGS
        .iter()
        .find(|(field, _)| *field == "MODEL")
        .unwrap();
    assert_eq!(map.get(*key).unwrap(), "B");
    assert_eq!(map["ro.product.vendor.model"], "B");
}

#[test]
fn custom_only_values_and_explicit_empty_reach_java() {
    let map = properties(
        "[apps.custom_props]\n'ro.product.model' = '__EMPTY__'\n'ro.build.display.id' = 'Display'",
    );
    assert_eq!(map["ro.product.model"], "");
    assert_eq!(map["ro.build.display.id"], "Display");
}

#[test]
fn deleted_value_is_not_simultaneously_applied() {
    let map = properties("model = 'A'\n[apps.custom_props]\n'ro.product.model' = '__DELETE__'");
    assert!(!map.contains_key("ro.product.model"));
}

#[test]
fn fingerprint_type_and_tags_have_java_mappings() {
    let map = properties("fingerprint = 'brand/product/device:16/ID/inc:user/release-keys'");
    for field in ["TYPE", "TAGS"] {
        let (_, key) = build_values::BUILD_STRINGS
            .iter()
            .find(|(name, _)| *name == field)
            .unwrap();
        assert!(map.contains_key(*key));
    }
    assert_eq!(map["ro.build.type"], "user");
    assert_eq!(map["ro.build.tags"], "release-keys");
}

#[test]
fn custom_sdk_is_validated_before_mutation() {
    for value in ["bad", "", "0", "-1", "4294967295"] {
        let map = HashMap::from([("ro.build.version.sdk".into(), value.into())]);
        assert!(build_values::sdk_int(&map).is_err(), "accepted {value}");
    }
    let map = properties("sdk_int = 35\n[apps.custom_props]\n'ro.build.version.sdk' = '37'");
    assert_eq!(build_values::sdk_int(&map), Ok(Some(37)));
}

#[test]
fn missing_sdk_is_left_real() {
    assert_eq!(build_values::sdk_int(&HashMap::new()), Ok(None));
}

#[test]
fn secondary_users_are_not_collapsed_to_the_owner() {
    let map = parse_packages("test.app 10123 0 /data/user/0/test.app default\n");
    assert_eq!(packages_for_uid(&map, 10123), ["test.app@0"]);
    assert_eq!(packages_for_uid(&map, 1010123), ["test.app@10"]);
    assert_eq!(packages_for_uid(&map, 99910123), ["test.app@999"]);
}

#[test]
fn shared_uid_keeps_all_packages_and_ignores_malformed_rows() {
    let map = parse_packages("test.a 10123\ntest.b 10123\ntest.a 10123\nbad -1\nbad nan\nshort\n");
    assert_eq!(packages_for_uid(&map, 10123), ["test.a@0", "test.b@0"]);
    assert!(packages_for_uid(&map, -1).is_empty());
    assert!(packages_for_uid(&map, 12345).is_empty());
}

#[test]
fn window_fallback_keeps_user_and_rejects_unknown_identity() {
    assert_eq!(
        parse_window_target("Window{abcd u999 test.app/.Main}"),
        Some("test.app@999".into())
    );
    assert_eq!(
        parse_window_target("ActivityRecord{abcd u10 test.app/.Main t1}"),
        Some("test.app@10".into())
    );
    assert_eq!(parse_window_target("Window{abcd test.app/.Main}"), None);
    assert_eq!(parse_window_target("null"), None);
}

#[test]
fn companion_frames_round_trip_at_the_size_limit() {
    for size in [1, 4096, MAX_FRAME_BYTES] {
        let payload = vec![b'x'; size];
        let mut wire = Vec::new();
        write_frame(&mut wire, &payload).unwrap();
        assert_eq!(read_frame(&mut Cursor::new(wire)).unwrap(), payload);
    }
}

#[test]
fn invalid_frame_length_is_rejected_before_body_read() {
    struct HeaderOnly {
        header: Cursor<Vec<u8>>,
    }
    impl Read for HeaderOnly {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            assert!(
                self.header.position() < 4,
                "attempted to read rejected body"
            );
            self.header.read(buf)
        }
    }
    for length in [0, (MAX_FRAME_BYTES + 1) as u32, u32::MAX] {
        let mut stream = HeaderOnly {
            header: Cursor::new(length.to_le_bytes().to_vec()),
        };
        assert_eq!(
            read_frame(&mut stream).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn truncated_frames_do_not_return_partial_payloads() {
    assert_eq!(
        read_frame(&mut Cursor::new(vec![1, 0])).unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
    assert_eq!(
        read_frame(&mut Cursor::new(vec![3, 0, 0, 0, 1]))
            .unwrap_err()
            .kind(),
        io::ErrorKind::UnexpectedEof
    );
}

#[test]
fn rejected_outbound_frame_writes_nothing() {
    for payload in [vec![], vec![0; MAX_FRAME_BYTES + 1]] {
        let mut wire = Vec::new();
        assert!(write_frame(&mut wire, &payload).is_err());
        assert!(wire.is_empty());
    }
}

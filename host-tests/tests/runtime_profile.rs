use device_faker_host_tests::{config::Config, runtime_profile::RuntimeProfile};

fn profile(body: &str) -> RuntimeProfile {
    toml::from_str(body).unwrap()
}

#[test]
fn missing_runtime_fields_keep_the_unload_path() {
    let cfg = Config::from_toml("[[apps]]\npackage='example.app'\nmodel='Test'").unwrap();
    let p = cfg.get_merged_config("example.app").unwrap().runtime;
    assert!(p.is_empty());
    assert!(p.validate().is_ok());
}

#[test]
fn selected_profile_is_specific_to_user_and_template() {
    let cfg = Config::from_toml("[templates.one]\npackages=['example.app@10']\n[templates.one.runtime]\nandroid_id='1234567890abcdef'\n[[apps]]\npackage='example.app@0'\n[apps.runtime]\nandroid_id='fedcba0987654321'").unwrap();
    assert_eq!(
        cfg.get_merged_config("example.app@10")
            .unwrap()
            .runtime
            .android_id
            .as_deref(),
        Some("1234567890abcdef")
    );
    assert_eq!(
        cfg.get_merged_config("example.app@0")
            .unwrap()
            .runtime
            .android_id
            .as_deref(),
        Some("fedcba0987654321")
    );
    assert!(cfg.get_merged_config("example.app@999").is_none());
}

#[test]
fn runtime_rejects_typographical_keys_instead_of_silent_success() {
    assert!(toml::from_str::<RuntimeProfile>("androiid_id='1234567890abcdef'").is_err());
}

#[test]
fn logical_sim_overrides_round_trip_without_losing_identifier_digits() {
    let p = profile(
        "imei='123456789012345'\n[sim_slots.0]\nimei='001234567890123'\nimsi='001001234567890'\nsim_state=0\n[sim_slots.1]\nphone_number='+15550000002'\nphone_type=2\nnetwork_type=20",
    );
    assert!(p.validate().is_ok());
    assert!(!p.is_empty());
    let json = serde_json::to_string(&p).unwrap();
    let restored: RuntimeProfile = serde_json::from_str(&json).unwrap();
    assert_eq!(p, restored);
    assert_eq!(
        restored.sim_slots["0"].imei.as_deref(),
        Some("001234567890123")
    );
    assert_eq!(restored.sim_slots["0"].sim_state, Some(0));
    assert!(
        !serde_json::to_value(RuntimeProfile::default())
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("sim_slots")
    );
}

#[test]
fn sim_slot_keys_and_values_are_strict_and_do_not_leak_supplied_values() {
    for slot in ["-1", "8", "01", "37", "physical0", ""] {
        let value = format!("[sim_slots.'{slot}']\nimei='001234567890123'");
        assert!(profile(&value).validate().is_err());
    }
    for value in [
        "imei='SECRET'",
        "meid='invalid'",
        "network_type=21",
        "phone_type=4",
        "sim_country_iso='CN'",
        "sim_state=12",
    ] {
        let error = profile(&format!("[sim_slots.1]\n{value}"))
            .validate()
            .unwrap_err();
        assert!(error.starts_with("runtime.sim_slots.1:"));
        assert!(!error.contains("SECRET"));
    }
    for value in [
        "android_id='0123456789abcdef'",
        "latitude=0.0",
        "sim_slots={}",
        "imie='001234567890123'",
        "imei=123",
    ] {
        assert!(toml::from_str::<RuntimeProfile>(&format!("[sim_slots.0]\n{value}")).is_err());
    }
}

#[test]
fn per_sim_configuration_stays_bound_to_the_selected_app() {
    let cfg = Config::from_toml("[[apps]]\npackage='example.one'\n[apps.runtime.sim_slots.1]\nimei='001234567890123'\n[[apps]]\npackage='example.two'\n[apps.runtime.sim_slots.0]\nimsi='001001234567890'").unwrap();
    let one = cfg.get_merged_config("example.one").unwrap();
    let two = cfg.get_merged_config("example.two").unwrap();
    assert_eq!(one.runtime.sim_slots.len(), 1);
    assert_eq!(two.runtime.sim_slots.len(), 1);
    assert!(!one.runtime.sim_slots.contains_key("0"));
    assert!(!two.runtime.sim_slots.contains_key("1"));
}

#[test]
fn identifiers_addresses_and_numeric_enums_are_validated() {
    for body in [
        "imei='123'",
        "meid='1234567890ABCG'",
        "android_id='not-an-id'",
        "local_ipv4='300.1.2.3'",
        "wifi_mac='00:11:22:33:44:GG'",
        "sim_operator='1234'",
        "network_type=21",
        "phone_type=-1",
        "sim_state=12",
        "cpu_cores=0",
        "gsf_id='18446744073709551616'",
        "network_country_iso='CN'",
    ] {
        assert!(profile(body).validate().is_err(), "{body}");
    }
    let p = profile(
        "imei='123456789012345'\nmeid='1234567890ABCD'\nandroid_id='1234567890abcdef'\nlocal_ipv4='192.168.2.5'\nwifi_mac='02:11:22:33:44:55'\nnetwork_type=20\ncpu_cores=8\ngsf_id='18446744073709551615'",
    );
    assert!(p.validate().is_ok());
}

#[test]
fn cpu_descriptions_cannot_inject_proc_fields_and_respect_utf8_limit() {
    for value in [
        "Model\nFeatures: fake".to_string(),
        "Model\tpart".to_string(),
        "型".repeat(86),
    ] {
        let p = RuntimeProfile {
            cpu_name: Some(value),
            ..Default::default()
        };
        assert!(p.validate().is_err());
    }
    let p = RuntimeProfile {
        cpu_name: Some("型".repeat(85)),
        cpu_hardware: Some("Test SoC".into()),
        cpu_cores: Some(256),
        ..Default::default()
    };
    assert!(p.validate().is_ok());
}

#[test]
fn location_is_atomic_finite_and_bounded() {
    for body in [
        "latitude=30.0",
        "longitude=120.0",
        "latitude=nan\nlongitude=120.0",
        "latitude=91.0\nlongitude=0.0",
        "latitude=0.0\nlongitude=181.0",
        "latitude=0.0\nlongitude=0.0\naccuracy=0.0",
        "altitude=20.0",
    ] {
        assert!(profile(body).validate().is_err(), "{body}");
    }
    assert!(
        profile("latitude=-90.0\nlongitude=180.0\naccuracy=1.0\naltitude=-2.0")
            .validate()
            .is_ok()
    );
}

#[test]
fn extension_lists_and_udid_require_explicit_semantics() {
    for body in [
        "gpu_extensions=['GL_EXT_one','GL_EXT_one']",
        "gpu_extensions=['GL_bad name']",
        "udid='123'",
        "udid_adapter=''",
    ] {
        assert!(profile(body).validate().is_err(), "{body}");
    }
    assert!(
        profile("gpu_extensions=[]\ngpu_capability_mode='filter'")
            .validate()
            .is_ok()
    );
}

#[test]
fn gpu_capability_changes_require_a_mode_and_valid_es_version() {
    for body in [
        "gpu_version='OpenGL ES 3.0'",
        "gpu_extensions=[]",
        "gpu_capability_mode='automatic'",
        "gpu_capability_mode='experimental'\ngpu_version='OpenGL ES 3.2.'",
        "gpu_capability_mode='filter'\ngpu_version='OpenGL ES 2.1'",
        "gpu_capability_mode='filter'\ngpu_version='OpenGL ES 3.20'",
        "gpu_capability_mode='filter'\ngpu_extensions=['GL_']",
    ] {
        assert!(profile(body).validate().is_err(), "{body}");
    }
    assert!(
        profile("gpu_vendor='Test'\ngpu_renderer='GPU'")
            .validate()
            .is_ok()
    );
    assert!(
        profile("gpu_capability_mode='experimental'\ngpu_version='OpenGL ES 3.2.1 Test'")
            .validate()
            .is_ok()
    );
}

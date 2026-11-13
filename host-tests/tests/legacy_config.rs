use device_faker_host_tests::config::Config;

#[test]
fn legacy_mapping_requests_are_diagnostics_not_memory_operations() {
    let config = Config::from_toml(
        "default_hide_maps = ['build_prop']\n\
         [[apps]]\npackage = 'test.inherit'\nmodel = 'Test'\n\
         [apps.runtime]\nandroid_id = '0123456789abcdef'\n\
         [[apps]]\npackage = 'test.empty'\nhide_maps = []\n\
         [templates.old]\npackages = ['test.template']\nhide_maps = ['default_prop']\n\
         [templates.blank]\npackages = ['test.blank']\nhide_maps = [' ', '']\n",
    )
    .unwrap();
    let inherited = config.get_merged_config("test.inherit").unwrap();
    assert!(inherited.ignored_hide_maps);
    assert_eq!(
        inherited.runtime.android_id.as_deref(),
        Some("0123456789abcdef")
    );
    assert_eq!(
        Config::build_merged_property_map_with_explicit(&inherited).0["ro.product.model"],
        "Test"
    );
    assert!(
        !config
            .get_merged_config("test.empty")
            .unwrap()
            .ignored_hide_maps
    );
    assert!(
        config
            .get_merged_config("test.template")
            .unwrap()
            .ignored_hide_maps
    );
    assert!(
        !config
            .get_merged_config("test.blank")
            .unwrap()
            .ignored_hide_maps
    );
}

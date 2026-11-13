use device_faker_host_tests::hooks::hook_build_fields;
use jni::{Env, EnvUnowned, InitArgsBuilder, JavaVM, jni_sig, jni_str, objects::JString};
use std::collections::HashMap;

fn model(env: &mut Env) -> anyhow::Result<String> {
    let object = env
        .get_static_field(
            jni_str!("android/os/Build"),
            jni_str!("MODEL"),
            jni_sig!("Ljava/lang/String;"),
        )?
        .l()?;
    let string = env.cast_local::<JString>(object)?;
    Ok(string.try_to_string(env)?)
}

#[test]
fn production_jni_writer_uses_final_values_and_contains_failures() -> anyhow::Result<()> {
    let class_path = format!("-Djava.class.path={}", env!("DF_TEST_JVM_CLASSES"));
    let args = InitArgsBuilder::new()
        .option(&class_path)
        .option("-Xcheck:jni")
        .build()?;
    let vm = JavaVM::new(args)?;
    vm.attach_current_thread(|env| -> anyhow::Result<()> {
        // This is the same JNI writer invoked from the Zygisk entry point.
        let mut unowned = unsafe { EnvUnowned::from_raw(env.get_raw()) };
        let mut values = HashMap::from([
            ("ro.product.model".into(), "Device Faker 模型 🚀".into()),
            ("ro.build.version.sdk".into(), "37".into()),
        ]);
        hook_build_fields(&mut unowned, &values)?;
        assert_eq!(model(env)?, "Device Faker 模型 🚀");
        assert_eq!(
            env.get_static_field(
                jni_str!("android/os/Build$VERSION"),
                jni_str!("SDK_INT"),
                jni_sig!("I")
            )?
            .i()?,
            37
        );
        let sdk = env
            .get_static_field(
                jni_str!("android/os/Build$VERSION"),
                jni_str!("SDK"),
                jni_sig!("Ljava/lang/String;"),
            )?
            .l()?;
        assert_eq!(env.cast_local::<JString>(sdk)?.try_to_string(env)?, "37");

        values.insert("ro.build.version.sdk".into(), "not-an-integer".into());
        values.insert("ro.product.model".into(), "must-not-apply".into());
        assert!(hook_build_fields(&mut unowned, &values).is_err());
        assert_eq!(model(env)?, "Device Faker 模型 🚀");

        values.remove("ro.build.version.sdk");
        values.insert("ro.soc.model".into(), "unsupported-on-fixture".into());
        assert!(hook_build_fields(&mut unowned, &values).is_err());
        assert!(
            !env.exception_check(),
            "module exception leaked into caller"
        );
        assert_eq!(
            model(env)?,
            "Device Faker 模型 🚀",
            "preflight failure partially applied fields"
        );

        values.remove("ro.soc.model");
        values.insert("ro.product.model".into(), "".into());
        hook_build_fields(&mut unowned, &values)?;
        assert_eq!(model(env)?, "");

        let _ = env.throw_new(
            jni_str!("java/lang/IllegalStateException"),
            jni_str!("caller-owned"),
        );
        assert!(hook_build_fields(&mut unowned, &values).is_err());
        assert!(
            env.exception_check(),
            "caller exception was incorrectly cleared"
        );
        env.exception_clear();
        Ok(())
    })
}

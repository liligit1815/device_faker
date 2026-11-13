use std::collections::HashMap;

use anyhow::Context;
use jni::{
    Env, EnvUnowned, Outcome, jni_sig, jni_str,
    objects::{JClass, JValue},
    strings::JNIString,
};

use crate::build_values::{BUILD_STRINGS, VERSION_STRINGS, sdk_int};

/// Use the resolved native property values, including explicit custom overrides.
/// Do not throw a new RuntimeException into the application on a module failure.
pub fn hook_build_fields(
    env: &mut EnvUnowned,
    properties: &HashMap<String, String>,
) -> anyhow::Result<()> {
    let sdk = sdk_int(properties).map_err(anyhow::Error::msg)?;
    let outcome = env
        .with_env(|env| -> anyhow::Result<()> {
            if env.exception_check() {
                anyhow::bail!("Build update skipped: JNI already has a pending exception");
            }
            let result = apply_fields(env, properties, sdk);
            if result.is_err() {
                // Only clear an exception produced by this update; report the Rust error.
                env.exception_clear();
            }
            result
        })
        .into_outcome();
    match outcome {
        Outcome::Ok(()) => Ok(()),
        Outcome::Err(error) => Err(error),
        Outcome::Panic(_) => anyhow::bail!("Build update panicked"),
    }
}

fn apply_fields(
    env: &mut Env,
    properties: &HashMap<String, String>,
    sdk: Option<i32>,
) -> anyhow::Result<()> {
    let build = env.find_class(jni_str!("android/os/Build"))?;
    let version = env.find_class(jni_str!("android/os/Build$VERSION"))?;

    // Resolve fields and allocate strings before the first mutation. This also
    // detects unsupported fields (SOC_MODEL is API 31+) without partial writes.
    let mut prepared = Vec::new();
    for (class, fields) in [(&build, BUILD_STRINGS), (&version, VERSION_STRINGS)] {
        for &(field, key) in fields {
            let Some(value) = properties.get(key) else {
                continue;
            };
            let field_name = JNIString::from(field);
            let original = env
                .get_static_field(class, &field_name, jni_sig!("Ljava/lang/String;"))?
                .l()?;
            let replacement = env.new_string(value)?;
            prepared.push((class, field_name, original, replacement));
        }
    }
    let original_sdk = if sdk.is_some() {
        Some(
            env.get_static_field(&version, jni_str!("SDK_INT"), jni_sig!("I"))?
                .i()?,
        )
    } else {
        None
    };

    for (index, (class, field, _, value)) in prepared.iter().enumerate() {
        if let Err(error) = env.set_static_field(
            *class,
            field,
            jni_sig!("Ljava/lang/String;"),
            JValue::Object(value),
        ) {
            env.exception_clear();
            for (class, field, original, _) in prepared[..=index].iter().rev() {
                if env
                    .set_static_field(
                        *class,
                        field,
                        jni_sig!("Ljava/lang/String;"),
                        JValue::Object(original),
                    )
                    .is_err()
                {
                    env.exception_clear();
                    log::error!("Build rollback failed for {field:?}");
                }
            }
            return Err(error).context("Build string update failed");
        }
    }
    if let (Some(value), Some(original)) = (sdk, original_sdk)
        && let Err(error) = set_sdk(env, &version, value)
    {
        env.exception_clear();
        if set_sdk(env, &version, original).is_err() {
            env.exception_clear();
        }
        for (class, field, original, _) in prepared.iter().rev() {
            if env
                .set_static_field(
                    *class,
                    field,
                    jni_sig!("Ljava/lang/String;"),
                    JValue::Object(original),
                )
                .is_err()
            {
                env.exception_clear();
                log::error!("Build rollback failed for {field:?}");
            }
        }
        return Err(error).context("Build SDK update failed");
    }
    Ok(())
}

fn set_sdk(env: &mut Env, class: &JClass, value: i32) -> jni::errors::Result<()> {
    env.set_static_field(
        class,
        jni_str!("SDK_INT"),
        jni_sig!("I"),
        JValue::Int(value),
    )
}

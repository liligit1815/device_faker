//! Root-only configuration transactions. The editor never replaces the live file itself.
use crate::{config::Config, runtime_profile::RuntimeProfile};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

pub const MAX_CONFIG: usize = 1024 * 1024;
const MAX_REQUEST: usize = 14 * MAX_CONFIG; // JSON escaping of two bounded TOML documents.
pub const DEVICE_KEYS: &[&str] = &[
    "runtime",
    "manufacturer",
    "brand",
    "marketname",
    "model",
    "name",
    "device",
    "product",
    "hardware",
    "board",
    "soc_model",
    "fingerprint",
    "build_id",
    "display_id",
    "incremental",
    "security_patch",
    "characteristics",
    "android_version",
    "sdk_int",
    "dpi",
    "custom_props",
    "force_denylist_unmount",
    "companion_resetprop",
    "hide_maps",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommitRequest {
    pub expected: Option<String>,
    pub content: String,
}

#[derive(Serialize)]
pub struct CommitResult {
    pub version: u8,
    pub committed: bool,
    pub state: &'static str,
    pub message: Option<String>,
}

fn check_keys(table: &toml::Table, allowed: &[&str], context: &str) -> Result<()> {
    for key in table.keys() {
        ensure!(
            allowed.contains(&key.as_str()),
            "{context}: 不支持的字段 {key}"
        );
    }
    Ok(())
}

/// Validate every template, including unattached templates, with the production parser.
pub fn validate(content: &str) -> Result<Config> {
    ensure!(content.len() <= MAX_CONFIG, "配置不能超过 1 MiB");
    let value: toml::Table =
        toml::from_str(content).map_err(|_| anyhow::anyhow!("配置 TOML 格式错误"))?;
    check_keys(
        &value,
        &[
            "revision",
            "bindings",
            "default_force_denylist_unmount",
            "debug",
            "templates",
            "apps",
            "default_hide_maps",
        ],
        "config",
    )?;
    let check_device = |table: &toml::Table, template: bool, context: &str| -> Result<()> {
        let mut keys = DEVICE_KEYS.to_vec();
        keys.extend(if template {
            vec![
                "packages",
                "version",
                "version_code",
                "author",
                "description",
            ]
        } else {
            vec!["package"]
        });
        check_keys(table, &keys, context)?;
        if template {
            for key in ["version", "author", "description"] {
                if let Some(value) = table.get(key) {
                    ensure!(
                        value
                            .as_str()
                            .is_some_and(|s| s.len() <= 4096 && !s.contains('\0')),
                        "{context}.{key}: 模板说明必须是有效字符串"
                    );
                }
            }
            if let Some(value) = table.get("version_code") {
                ensure!(
                    value
                        .as_integer()
                        .is_some_and(|v| (0..=9_007_199_254_740_991).contains(&v)),
                    "{context}.version_code: 必须是安全范围内的非负整数"
                );
            }
        }
        for key in DEVICE_KEYS.iter().filter(|key| {
            ![
                "runtime",
                "sdk_int",
                "dpi",
                "custom_props",
                "force_denylist_unmount",
                "companion_resetprop",
                "hide_maps",
            ]
            .contains(key)
        }) {
            if let Some(value) = table.get(*key) {
                let text = value
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("{context}.{key}: 必须是字符串"))?;
                ensure!(
                    text.len() <= 4096 && !text.contains('\0'),
                    "{context}.{key}: 内容过长或包含 NUL"
                );
            }
        }
        if let Some(sdk) = table.get("sdk_int") {
            ensure!(
                sdk.as_str() == Some("__DELETE__")
                    || sdk
                        .as_integer()
                        .is_some_and(|v| (1..=i32::MAX as i64).contains(&v)),
                "{context}.sdk_int: 必须是正整数或 __DELETE__"
            );
        }
        if let Some(dpi) = table.get("dpi") {
            ensure!(
                dpi.as_integer().is_some_and(|v| (120..=640).contains(&v)),
                "{context}.dpi: 必须是 120–640 的整数"
            );
        }
        if let Some(props) = table.get("custom_props") {
            let props = props
                .as_table()
                .ok_or_else(|| anyhow::anyhow!("{context}.custom_props: 必须是属性表"))?;
            for (key, val) in props {
                ensure!(
                    !key.is_empty()
                        && key.len() <= 256
                        && key
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
                    "{context}.custom_props: 属性名无效"
                );
                let val = val
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("{context}.custom_props: 属性值必须是字符串"))?;
                ensure!(
                    val.len() <= 4096 && !val.contains('\0'),
                    "{context}.custom_props: 属性值过长或包含 NUL"
                );
                if key == "ro.build.version.sdk" && val != "__DELETE__" {
                    ensure!(
                        val.parse::<i32>().is_ok_and(|v| v > 0),
                        "{context}.custom_props.ro.build.version.sdk: 必须是正整数"
                    );
                }
            }
        }
        if let Some(runtime) = table.get("runtime") {
            let parsed: RuntimeProfile = runtime
                .clone()
                .try_into()
                .map_err(|_| anyhow::anyhow!("{context}.runtime: 字段名或类型错误"))?;
            parsed
                .validate()
                .map_err(|e| anyhow::anyhow!("{context}.{e}"))?;
        }
        Ok(())
    };
    if let Some(templates) = value.get("templates") {
        for (name, template) in templates
            .as_table()
            .ok_or_else(|| anyhow::anyhow!("templates 必须是表"))?
        {
            ensure!(
                !name.trim().is_empty() && name == name.trim(),
                "模板名称不能为空或带首尾空白"
            );
            check_device(
                template
                    .as_table()
                    .ok_or_else(|| anyhow::anyhow!("模板必须是表"))?,
                true,
                &format!("templates.{name}"),
            )?;
        }
    }
    if let Some(apps) = value.get("apps") {
        for (index, app) in apps
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("apps 必须是数组"))?
            .iter()
            .enumerate()
        {
            check_device(
                app.as_table()
                    .ok_or_else(|| anyhow::anyhow!("应用配置必须是表"))?,
                false,
                &format!("apps[{index}]"),
            )?;
        }
    }
    let config =
        Config::from_toml(content).map_err(|_| anyhow::anyhow!("配置字段类型或安装绑定无效"))?;
    let targets = config.apps.iter().map(|a| a.package.as_str()).chain(
        config
            .templates
            .values()
            .flat_map(|t| t.packages.iter().map(String::as_str)),
    );
    let mut selected = std::collections::HashSet::new();
    for key in targets {
        let (package, user) = crate::identity::config_target_key(key)?;
        let canonical = format!("{package}@{user}");
        selected.insert(canonical.clone());
        ensure!(
            config.revision.is_some() && config.bindings.contains_key(&canonical),
            "{canonical}: 尚未绑定当前安装"
        );
        let target = crate::profile_snapshot::Target {
            package: package.to_string(),
            user,
            uid: config.bindings[&canonical].uid,
        };
        ensure!(
            crate::profile_snapshot::Snapshot::select(&config, &target)
                .inactive
                .is_none(),
            "{canonical}: 合并配置无效或超过单应用大小限制"
        );
    }
    ensure!(selected.len() <= 1024, "应用数量超过限制");
    Ok(config)
}

fn private_dir(path: &Path) -> Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir()
            && meta.uid() == 0
            && meta.mode() & 0o077 == 0
            && fs::canonicalize(path)? == path,
        "配置目录权限异常"
    );
    Ok(())
}
fn open_private(path: &Path, write: bool) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .create(write)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.uid() == 0 && meta.nlink() == 1 && meta.mode() & 0o022 == 0,
        "配置文件权限异常"
    );
    Ok(file)
}
fn read_optional(path: &Path, limit: usize) -> Result<Option<String>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let mut text = String::new();
    open_private(path, false)?
        .take(limit as u64 + 1)
        .read_to_string(&mut text)?;
    ensure!(text.len() <= limit, "配置文件超过大小限制");
    Ok(Some(text))
}
fn replace(directory: &Path, name: &str, text: &str) -> Result<()> {
    let temporary = directory.join(format!("{name}.transaction"));
    let mut file = open_private(&temporary, true)?;
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.set_len(0)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&temporary, directory.join(name))?;
    File::open(directory)?.sync_all()?;
    Ok(())
}

pub fn commit(directory: &Path, request: CommitRequest) -> Result<()> {
    commit_with_check(directory, request, || Ok(()))
}
fn commit_with_check(
    directory: &Path,
    request: CommitRequest,
    after_write: impl FnOnce() -> Result<()>,
) -> Result<()> {
    ensure!(unsafe { libc::geteuid() } == 0, "配置提交需要 root");
    private_dir(directory)?;
    validate(&request.content)?;
    ensure!(
        request
            .expected
            .as_ref()
            .is_none_or(|v| v.len() <= MAX_CONFIG),
        "旧配置超过大小限制"
    );
    let lock = open_private(&directory.join("editor.lock"), true)?;
    ensure!(
        unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "另一次保存尚未结束，请稍后重试"
    );
    let path = directory.join("config.toml");
    let old = read_optional(&path, MAX_CONFIG)?;
    ensure!(
        old.as_deref().map(str::trim) == request.expected.as_deref().map(str::trim),
        "配置已被其他窗口修改，请重新加载后再保存"
    );
    if let Some(ref old) = old {
        replace(directory, "config.previous.toml", old)?;
    }
    // Preserve the previous version before publishing; roll back all failures after rename.
    let result = (|| {
        replace(directory, "config.toml", &request.content)?;
        after_write()?;
        ensure!(
            read_optional(&path, MAX_CONFIG)?.as_deref() == Some(&request.content),
            "配置写后校验失败"
        );
        Ok(())
    })();
    if let Err(error) = result {
        let restore = match old {
            Some(ref content) => replace(directory, "config.toml", content),
            None => {
                if path.exists() {
                    fs::remove_file(&path)?;
                }
                File::open(directory)?.sync_all().map_err(Into::into)
            }
        };
        if restore.is_err() {
            bail!("配置恢复未完成，请重新读取当前配置；上一版保存在 config.previous.toml");
        }
        return Err(error);
    }
    Ok(())
}

pub fn commit_file(request_path: &Path) -> CommitResult {
    let result = (|| {
        let directory = Path::new("/data/adb/device_faker_ext/config");
        ensure!(
            request_path.parent() == Some(directory)
                && request_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("editor-request-") && s.ends_with(".json")),
            "配置请求路径无效"
        );
        private_dir(directory)?;
        let text = read_optional(request_path, MAX_REQUEST)?
            .ok_or_else(|| anyhow::anyhow!("配置请求不存在"))?;
        let request: CommitRequest =
            serde_json::from_str(&text).map_err(|_| anyhow::anyhow!("配置请求格式错误"))?;
        fs::remove_file(request_path)?;
        commit(directory, request)
    })();
    match result {
        Ok(()) => CommitResult {
            version: 1,
            committed: true,
            state: "committed",
            message: None,
        },
        Err(e) => CommitResult {
            version: 1,
            committed: false,
            state: "rejected",
            message: Some(e.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Directory(std::path::PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "df-config-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn request(expected: Option<&str>, content: &str) -> CommitRequest {
        CommitRequest {
            expected: expected.map(str::to_string),
            content: content.into(),
        }
    }
    #[test]
    fn configuration_shorthand_keeps_explicit_installation_binding() {
        let binding = format!(
            "revision='11111111-1111-4111-8111-111111111111'\n[bindings.'io.test.app@0']\nuid=10001\nsigners=['{}']\n",
            "a".repeat(64)
        );
        for selection in [
            "[templates.test]\npackages=['io.test.app']\nmodel='test'",
            "[[apps]]\npackage='io.test.app'\nmodel='test'",
            "[templates.test]\npackages=['io.test.app@0']\nmodel='test'",
        ] {
            assert!(validate(&format!("{binding}{selection}")).is_ok());
        }
        // Bare configuration never supplies a clone binding or weakens binding keys.
        assert!(
            validate(&format!(
                "{binding}[templates.test]\npackages=['io.test.app@10']"
            ))
            .is_err()
        );
        assert!(validate(&binding.replace("io.test.app@0", "io.test.app")).is_err());
        for invalid in [
            "io.test.app@",
            "io.test.app@01",
            "io.test.app@-1",
            "io.test.app@21474",
            "io.test.app@0@10",
            "invalid",
        ] {
            assert!(crate::identity::config_target_key(invalid).is_err());
        }
        assert_eq!(
            crate::identity::config_target_key("io.test.app").unwrap(),
            ("io.test.app", 0)
        );
        assert_eq!(
            crate::identity::config_target_key("io.test.app@10").unwrap(),
            ("io.test.app", 10)
        );
        assert!(crate::identity::target_key("io.test.app").is_err());
    }
    #[test]
    fn whole_document_validation_rejects_unused_invalid_templates_and_overflow() {
        for text in [
            "[templates.bad.runtime]\nunexpected='secret'",
            "[templates.bad.runtime]\nimei=12345",
            "[templates.bad]\nsdk_int=4294967296",
            "[templates.bad]\nsdk_int=-1",
            "[templates.bad]\ndpi=641",
            "[templates.bad]\nunknown=1",
            "[templates.bad.runtime]\nlatitude=1.0",
            "[templates.bad.runtime.sim_slots.2]\nimei='bad'",
            "[templates.bad]\npackages=['io.test.app@10']",
        ] {
            assert!(validate(text).is_err(), "accepted invalid input: {text}");
        }
        assert!(validate(&"#".repeat(MAX_CONFIG + 1)).is_err());
        assert!(validate("[templates.valid]\nsdk_int='__DELETE__'\ndpi=420\nhardware='test'\n[templates.valid.runtime]\nsim_state=0\nnetwork_type=0").is_ok());
    }
    #[test]
    fn rejected_save_and_post_write_failure_leave_original_bytes() {
        let dir = Directory::new();
        let original = "[templates.test]\nmodel='original'\n";
        commit(&dir.0, request(None, original)).unwrap();
        assert!(
            commit(
                &dir.0,
                request(Some(original), "[templates.bad.runtime]\nimei=1")
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml")).unwrap(),
            original
        );
        let failure = commit_with_check(&dir.0, request(Some(original), "debug=true"), || {
            bail!("injected verification failure")
        });
        assert!(failure.is_err());
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml")).unwrap(),
            original
        );
        assert_eq!(
            fs::read_to_string(dir.0.join("config.previous.toml")).unwrap(),
            original
        );
        commit(&dir.0, request(Some(original), "debug=true")).unwrap();
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml")).unwrap(),
            "debug=true"
        );
    }
    #[test]
    fn compare_and_swap_lock_and_symlink_fail_closed() {
        let dir = Directory::new();
        commit(&dir.0, request(None, "debug=true")).unwrap();
        assert!(commit(&dir.0, request(Some("debug=false"), "debug=false")).is_err());
        let lock = open_private(&dir.0.join("editor.lock"), true).unwrap();
        assert_eq!(
            unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        assert!(commit(&dir.0, request(Some("debug=true"), "debug=false")).is_err());
        drop(lock);
        let outside = dir.0.join("outside");
        fs::write(&outside, "untouched").unwrap();
        symlink(&outside, dir.0.join("config.toml.transaction")).unwrap();
        assert!(commit(&dir.0, request(Some("debug=true"), "debug=false")).is_err());
        assert_eq!(fs::read_to_string(outside).unwrap(), "untouched");
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml")).unwrap(),
            "debug=true"
        );
    }
}

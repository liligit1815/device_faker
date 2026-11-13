#[cfg(target_os = "android")]
mod atexit;
mod authenticated_frame;
mod bounded_command;
mod build_values;
mod companion;
mod config;
mod cow_props;
#[allow(dead_code)]
mod diagnostic_report;
#[cfg(target_os = "android")]
mod fg_observer;
#[cfg(target_os = "android")]
mod file_logger;
mod foreground_identity;
mod foreground_snapshot;
mod framing;
mod global_android;
mod global_session;
mod hooks;
mod identity;
mod process_identity;
mod profile_broker;
mod profile_snapshot;
mod profile_storage;
mod prop_backend;
mod runtime;
mod runtime_profile;
mod session_policy;
mod session_storage;

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use companion::{handle_companion_request, spoof_system_props_via_companion};
use config::Config;
use hooks::hook_build_fields;
use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault};
use log::{LevelFilter, error, info, warn};
use zygisk_api::{
    ZygiskModule,
    api::{V4, ZygiskApi, v4::ZygiskOption},
    raw::ZygiskRaw,
};

/// 版本 banner 用的构建标识：`v1.6.0 (16e269f, built 2026-10-31 04:28:53 +08:00)`。
///
/// - `DF_GIT_HASH` / `DF_BUILD_EPOCH` 由 `build.rs` 在编译期注入（工作区脏会带 `-dirty`）；
/// - 时间按**设备本地时区**渲染并附 UTC 偏移——真机上排查「时钟/时区」相关问题时，
///   能一眼看出这份日志是哪个构建、在什么本地时间编出来的；
/// - 用 `localtime_r` 而不是引 `chrono`：这里只需要一个时间点，不值得为它加依赖。
pub(crate) fn build_ident() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let hash = option_env!("DF_GIT_HASH").unwrap_or("unknown");
    let built = option_env!("DF_BUILD_EPOCH")
        .and_then(format_epoch_local)
        .unwrap_or_else(|| "unknown".to_string());

    format!("v{version} ({hash}, built {built})")
}

/// epoch 秒 → 设备本地时间字符串（`YYYY-MM-DD HH:MM:SS ±HH:MM`），失败返回 `None`。
#[cfg(any(target_os = "android", target_os = "linux"))]
fn format_epoch_local(epoch: &str) -> Option<String> {
    let secs = epoch.trim().parse::<libc::time_t>().ok()?;

    // SAFETY: `tm` 全零对 libc 是合法输入，`localtime_r` 会覆盖它；返回值非空即写入成功。
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::localtime_r(&secs, &mut tm) };
    if result.is_null() {
        return None;
    }

    let offset = tm.tm_gmtoff;
    let sign = if offset < 0 { '-' } else { '+' };
    let offset_secs = offset.abs();

    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        sign,
        offset_secs / 3600,
        (offset_secs % 3600) / 60,
    ))
}

/// 非 android/linux 目标（本地 `cargo check` 主机侧）不做本地时间格式化。
#[cfg(not(any(target_os = "android", target_os = "linux")))]
fn format_epoch_local(_epoch: &str) -> Option<String> {
    None
}

#[derive(Default)]
struct MyModule {
    runtime: std::cell::RefCell<runtime::RuntimeState>,
}

impl ZygiskModule for MyModule {
    type Api = V4;

    fn on_load(&self, _api: ZygiskApi<V4>, _env: EnvUnowned) {
        #[cfg(target_os = "android")]
        file_logger::init_buffer_only();
    }

    fn pre_app_specialize(
        &self,
        mut api: ZygiskApi<V4>,
        mut env: EnvUnowned,
        args: &mut <V4 as ZygiskRaw>::AppSpecializeArgs,
    ) {
        if let Err(err) = self.handle_app_specialize(&mut api, &mut env, args) {
            error!("pre_app_specialize failed: {err:?}");
        }
    }

    fn post_app_specialize(
        &self,
        mut api: ZygiskApi<V4>,
        mut env: EnvUnowned,
        _args: &<V4 as ZygiskRaw>::AppSpecializeArgs,
    ) {
        let result = self.runtime.borrow_mut().install(&mut env);
        self.runtime
            .borrow_mut()
            .publish_diagnostics(result.is_ok());
        if let Err(error) = result {
            error!("Resident runtime installation failed: {error:#}");
        }
        if !self.runtime.borrow().must_remain_loaded() {
            api.set_option(ZygiskOption::DlCloseModuleLibrary);
        }
    }

    fn pre_server_specialize(
        &self,
        mut api: ZygiskApi<V4>,
        _env: EnvUnowned,
        _args: &mut <V4 as ZygiskRaw>::ServerSpecializeArgs,
    ) {
        api.set_option(ZygiskOption::DlCloseModuleLibrary);
    }
}

impl MyModule {
    fn handle_app_specialize(
        &self,
        api: &mut ZygiskApi<V4>,
        env: &mut EnvUnowned,
        args: &mut <V4 as ZygiskRaw>::AppSpecializeArgs,
    ) -> anyhow::Result<()> {
        let result = self.do_handle_app_specialize(api, env, args);
        self.runtime.borrow_mut().record_preparation(result.is_ok());

        if !self.runtime.borrow().must_remain_loaded() {
            api.set_option(ZygiskOption::DlCloseModuleLibrary);
        }

        // 在 pre_app_specialize 退出前统一 flush，确保 on_load + specialize 期间
        // 产生的所有日志都能发给 companion 落盘。
        if let Err(e) = flush_log_buffer_to_companion(api) {
            // 这里不能用 error!，否则会产生新的日志又无法 flush。
            // 静默失败，日志将丢失。
            let _ = e;
        }

        result
    }

    fn do_handle_app_specialize(
        &self,
        api: &mut ZygiskApi<V4>,
        env: &mut EnvUnowned,
        args: &mut <V4 as ZygiskRaw>::AppSpecializeArgs,
    ) -> anyhow::Result<()> {
        let package_name = Self::extract_package_name(env, args)?;
        let user_id = Self::extract_android_user_id(args);
        let package_with_user = format!("{package_name}@{user_id}");

        let uid = u32::try_from(*args.uid).context("invalid specialization UID")?;
        let target = profile_snapshot::Target {
            package: package_name.clone(),
            user: user_id,
            uid,
        };
        if target.validate().is_err() {
            api.set_option(ZygiskOption::DlCloseModuleLibrary);
            return Ok(());
        }
        let response = companion::send_companion_command(
            api,
            &companion::CompanionRequest::Profile(target.clone()),
        )?;
        anyhow::ensure!(response.status == 0, "application profile unavailable");
        let snapshot = response
            .profile
            .context("missing application profile snapshot")?;
        snapshot.validate(&target)?;
        let debug = snapshot.debug;
        configure_log_level(debug);
        if debug && snapshot.template_conflicts > 1 {
            warn!(
                "Application has {} conflicting templates; first matching template wins",
                snapshot.template_conflicts
            );
        }
        let Some(merged) = snapshot.merged else {
            api.set_option(ZygiskOption::DlCloseModuleLibrary);
            return Ok(());
        };
        self.runtime.borrow_mut().begin_diagnostics(
            &args.app_data_dir.to_string(),
            snapshot.revision.as_deref().unwrap_or_default(),
            !merged.runtime.is_empty(),
        );
        // Only this application's immutable, authenticated input enters the child.
        if debug {
            info!(
                "Application profile revision {}",
                snapshot.revision.as_deref().unwrap_or("unavailable")
            );
        }

        if merged.force_denylist_unmount {
            api.set_option(ZygiskOption::ForceDenylistUnmount);
            if debug {
                info!("Force denylist unmount enabled for {package_name}");
            }
        }

        // ── 统一执行流（按需调度）──────────────────────────────────────────
        // Resolve precedence once, before any Java or native mutation.
        let (prop_map, explicit_props) = Config::build_merged_property_map_with_explicit(&merged);
        build_values::sdk_int(&prop_map).map_err(anyhow::Error::msg)?;
        self.runtime.borrow_mut().prepare(
            api,
            env,
            &merged.runtime,
            &args.app_data_dir.to_string(),
        )?;
        // ① JNI fields consume the same final values as the native property engine.
        hook_build_fields(env, &prop_map)?;
        if debug {
            info!("Build fields faked successfully");
        }

        // Legacy hide_maps removed memory still referenced by bionic and apps.
        // Accept old configuration for migration, but never unmap these areas.
        if merged.ignored_hide_maps {
            warn!("Legacy hide_maps is disabled: cached property pointers must remain valid");
        }

        // ② COW 属性伪造（per-process，覆盖 native 读取，零模块驻留）
        //    companion_resetprop = true adds a global companion session to COW.
        if debug {
            info!(
                "Property map: {} entries ({} explicit custom_props)",
                prop_map.len(),
                explicit_props.len()
            );
        }

        if merged.companion_resetprop {
            self.runtime.borrow_mut().global_requested();
            // 全属性走 companion resetprop（getprop 和进程内读取一致）。
            //
            // 同时在进程内做一遍 COW（hybrid）：
            //   1. 消除 D1 冷启动窗口 —— 全局 properties 要等 `FG == 包名` 事件才 apply，
            //      在这之前 app 早期读取会看到真值；进程内 patch 发生在
            //      `pre_app_specialize`，早于任何 app 代码。
            //   2. 修复「app 域不可读的属性区」（如 HyperOS 的 vendor_default_prop）：
            //      companion 写得进文件但 app 读不到，只有进程内私有副本可见。
            //   3. COW 克隆会把被克隆节点的 `context_` 改写成 app 可读 context
            //      （见 `PropBackend::repoint_area_and_relabel`），否则 bionic 在
            //      specialize 后的 SELinux 复查会 munmap 掉克隆（真机实测）。
            // 全局请求异步登记，由完整前台集合仲裁；冲突时全局保留真值。
            // 进程内 COW 已生效不代表全局 resetprop 已被激活。
            match cow_props::apply_cow_spoof(&prop_map, &explicit_props) {
                Ok(unfound) => self.runtime.borrow_mut().property_issues(unfound.len()),
                Err(_) => self.runtime.borrow_mut().property_issues(1),
            }

            let delete_props = Config::build_delete_props_list(&merged);
            if !prop_map.is_empty() || !delete_props.is_empty() || merged.dpi.is_some() {
                if let Err(e) = spoof_system_props_via_companion(
                    api,
                    &prop_map,
                    &explicit_props,
                    &delete_props,
                    &package_with_user,
                    merged.dpi,
                    debug,
                ) {
                    error!("Companion resetprop (full) failed: {e:?}");
                    self.runtime.borrow_mut().property_issues(1);
                } else if debug {
                    info!(
                        "Companion resetprop registered: {} set + {} delete for {package_name}",
                        prop_map.len(),
                        delete_props.len()
                    );
                }
            }
        } else {
            // 严格 COW：COW 无法处理的属性不再降级为全局 resetprop——
            // 自动 fallback 会修改全局属性（getprop/其他 app 可见），破坏
            // COW 模式的 per-process 隔离承诺。需要全局生效（getprop 子进程
            // 可见、__DELETE__ 删除属性）时显式开启 companion_resetprop。
            let unfound_props = match cow_props::apply_cow_spoof(&prop_map, &explicit_props) {
                Ok(unfound) => unfound,
                Err(e) => {
                    error!("COW spoof failed: {e:?}");
                    self.runtime.borrow_mut().property_issues(1);
                    Vec::new()
                }
            };

            self.runtime
                .borrow_mut()
                .property_issues(unfound_props.len());

            for (key, value) in &unfound_props {
                warn!(
                    "Strict COW cannot apply '{key}' ({} bytes) for {package_name}; \
                     enable companion_resetprop for global fallback",
                    value.len()
                );
            }

            let delete_props = Config::build_delete_props_list(&merged);
            self.runtime
                .borrow_mut()
                .property_issues(delete_props.len());
            for key in &delete_props {
                warn!(
                    "Strict COW cannot delete '{key}' for {package_name}; \
                     enable companion_resetprop to use __DELETE__"
                );
            }

            // dpi 与属性伪装无关（companion 经 wm density 修改全局 settings），
            // 配置了仍走 companion。
            if merged.dpi.is_some() {
                self.runtime.borrow_mut().global_requested();
                let empty: HashMap<String, String> = HashMap::new();
                let no_explicit: HashSet<String> = HashSet::new();
                if let Err(e) = spoof_system_props_via_companion(
                    api,
                    &empty,
                    &no_explicit,
                    &[],
                    &package_with_user,
                    merged.dpi,
                    debug,
                ) {
                    error!("Companion dpi failed: {e:?}");
                    self.runtime.borrow_mut().property_issues(1);
                } else if debug {
                    info!("Companion dpi request registered for {package_name}");
                }
            }
        }

        // ②-bis 不可读 context 的进程内合成（S4）
        //   有些属性区对 app 域不可读（如 HyperOS 的 vendor_default_prop）：companion
        //   全局 resetprop 写得进文件但 app 读不到，严格 COW 也会因「路由区未映射」
        //   跳过。这里对 custom_props 里**显式**写出的这类 key，在进程内合成匿名
        //   属性区并挂到对应 context 节点，使 SystemProperties.get 在本进程可见。
        //   两种模式都执行：它只补「本进程永远读不到」的缺口，不改任何真实映射。
        if let Err(e) = cow_props::apply_unreadable_ctx_synth(&prop_map, &explicit_props) {
            self.runtime.borrow_mut().property_issues(1);
            warn!("Unreadable-context property synth failed: {e:#}");
        }

        // Resident hook targets retain both libraries through process exit.
        Ok(())
    }

    fn extract_android_user_id(args: &<V4 as ZygiskRaw>::AppSpecializeArgs) -> u32 {
        // Android 的 app UID = userId * 100000 + appId
        // 这里的 userId 对应 /data/user/<userId>/... 里的数字
        const AID_USER_OFFSET: u32 = 100_000;
        let uid = *args.uid;
        if uid <= 0 {
            return 0;
        }
        (uid as u32) / AID_USER_OFFSET
    }

    fn extract_package_name(
        env: &mut EnvUnowned,
        args: &<V4 as ZygiskRaw>::AppSpecializeArgs,
    ) -> anyhow::Result<String> {
        let result: String = env
            .with_env(|_jenv| -> Result<String, jni::errors::Error> {
                let app_data_dir = args.app_data_dir.to_string();

                if let Some(package) = app_data_dir.rsplit('/').next()
                    && !package.is_empty()
                {
                    return Ok(package.to_string());
                }

                let nice_name = args.nice_name.to_string();

                let mut nice_name: String = nice_name;
                if let Some(idx) = nice_name.find(':') {
                    nice_name.truncate(idx);
                }

                Ok(nice_name)
            })
            .resolve::<ThrowRuntimeExAndDefault>();
        Ok(result)
    }
}

fn configure_log_level(debug_enabled: bool) {
    let level = if debug_enabled {
        LevelFilter::Info
    } else {
        // 非 debug 不打印任何日志（Error 也不落盘）。
        LevelFilter::Off
    };
    log::set_max_level(level);
}

fn flush_log_buffer_to_companion(api: &mut ZygiskApi<V4>) -> anyhow::Result<()> {
    let lines = file_logger::drain_lines();
    if lines.is_empty() {
        return Ok(());
    }

    let request = companion::CompanionRequest::WriteLog(companion::WriteLogRequest { lines });
    let response = companion::send_companion_command(api, &request)?;
    if response.status != 0 {
        anyhow::bail!(
            response
                .message
                .unwrap_or_else(|| "companion write log failed".to_string())
        );
    }
    Ok(())
}

// Note: The register_module macro should handle the EnvUnowned properly
// The unwrap_unchecked issue is a macro expansion problem in jni 0.22
// We'll let the macro handle this internally
zygisk_api::register_module!(MyModule);
zygisk_api::register_companion!(handle_companion_request);

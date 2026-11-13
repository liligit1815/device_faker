//! Standalone resident backend loaded only in selected application processes.
use crate::runtime_profile::RuntimeProfile;
use anyhow::{Context, bail};
use jni::{
    EnvUnowned, Outcome, jni_sig, jni_str,
    sys::{JNIEnv, jstring},
};
use std::{
    ffi::{CStr, CString},
    fs::File,
    io::Read,
    os::fd::FromRawFd,
};
use zygisk_api::api::{V4, ZygiskApi};

type Prepare = unsafe extern "C" fn(*mut JNIEnv, *const u8, usize) -> i32;
type Install = unsafe extern "C" fn(*mut JNIEnv, jstring, i32) -> i32;
type ReadReport = unsafe extern "C" fn() -> *const libc::c_char;
type SetAppDataDir = unsafe extern "C" fn(*const libc::c_char) -> i32;

#[derive(Default)]
pub struct RuntimeState {
    // Once dlopen/initialization has begun, never unload: a failed Init may
    // already have installed some ART hooks. Process exit owns reclamation.
    resident: bool,
    pending: Option<(Install, String, i32)>,
    report_reader: Option<ReadReport>,
    diagnostic: Option<(String, crate::diagnostic_report::Report)>,
}

impl RuntimeState {
    pub fn begin_diagnostics(&mut self, path: &str, revision: &str, requested: bool) {
        if let (Ok(process), Ok(boot)) = (
            crate::process_identity::ProcessIdentity::current(),
            crate::profile_broker::boot_id(),
        ) {
            self.diagnostic = Some((
                path.to_string(),
                crate::diagnostic_report::Report {
                    version: 1,
                    boot,
                    process,
                    revision: revision.to_string(),
                    preparation_ok: false,
                    runtime_requested: requested,
                    install_ok: false,
                    property_failures: 0,
                    global_requested: false,
                    registration: String::new(),
                },
            ));
        }
    }
    pub fn record_preparation(&mut self, ok: bool) {
        if let Some((_, report)) = &mut self.diagnostic {
            report.preparation_ok = ok;
        }
    }
    pub fn property_issues(&mut self, count: usize) {
        if let Some((_, report)) = &mut self.diagnostic {
            report.property_failures = report
                .property_failures
                .saturating_add(count.min(u32::MAX as usize) as u32);
        }
    }
    pub fn global_requested(&mut self) {
        if let Some((_, report)) = &mut self.diagnostic {
            report.global_requested = true;
        }
    }
    pub fn publish_diagnostics(&mut self, ok: bool) {
        let Some((path, report)) = &mut self.diagnostic else {
            return;
        };
        report.install_ok = ok
            && report.preparation_ok
            && (!report.runtime_requested || self.report_reader.is_some());
        if let Some(reader) = self.report_reader {
            let text = unsafe { reader() };
            if !text.is_null() {
                report.registration = unsafe { CStr::from_ptr(text) }
                    .to_string_lossy()
                    .into_owned();
            }
        }
        if report.runtime_requested && report.registration.is_empty() {
            report.install_ok = false;
        }
        // Missing storage (e.g. locked credential storage) is reported as unknown by the UI.
        let _ = crate::diagnostic_report::write(std::path::Path::new(path), report);
    }
    pub fn must_remain_loaded(&self) -> bool {
        self.resident
    }

    pub fn prepare(
        &mut self,
        api: &ZygiskApi<V4>,
        env: &mut EnvUnowned,
        profile: &RuntimeProfile,
        app_data_dir: &str,
    ) -> anyhow::Result<()> {
        profile.validate().map_err(anyhow::Error::msg)?;
        if profile.is_empty() {
            return Ok(());
        }
        let json = serde_json::to_string(profile)?;
        let raw_fd = api.get_module_dir();
        if raw_fd < 0 {
            bail!("Zygisk module directory unavailable");
        }
        // getModuleDir transfers this descriptor to the module; all accesses
        // finish before specialization and before it is closed here.
        let _directory = unsafe { File::from_raw_fd(raw_fd) };
        let root = format!("/proc/self/fd/{raw_fd}/runtime");
        let mut dex = Vec::new();
        File::open(format!("{root}/runtime.dex"))?
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut dex)?;
        if dex.len() > 8 * 1024 * 1024 || !dex.starts_with(b"dex\n") {
            bail!("Invalid runtime DEX");
        }
        let path = CString::new(format!("{root}/arm64-v8a/libdf_runtime.so"))?;
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            let error = unsafe { libc::dlerror() };
            let message = if error.is_null() {
                "unknown loader error".into()
            } else {
                unsafe { CStr::from_ptr(error) }
                    .to_string_lossy()
                    .into_owned()
            };
            bail!("Runtime loading failed: {message}");
        }
        self.resident = true;
        // The handle intentionally lives until process exit (no dlclose).
        let prepare = unsafe { libc::dlsym(handle, c"df_runtime_prepare".as_ptr()) };
        let install = unsafe { libc::dlsym(handle, c"df_runtime_install".as_ptr()) };
        let read_report = unsafe { libc::dlsym(handle, c"df_runtime_report".as_ptr()) };
        let set_app_data_dir =
            unsafe { libc::dlsym(handle, c"df_runtime_set_app_data_dir".as_ptr()) };
        if prepare.is_null()
            || install.is_null()
            || set_app_data_dir.is_null()
            || read_report.is_null()
        {
            bail!("Runtime ABI is incomplete");
        }
        self.report_reader =
            Some(unsafe { std::mem::transmute::<*mut libc::c_void, ReadReport>(read_report) });
        let prepare: Prepare = unsafe { std::mem::transmute(prepare) };
        let install: Install = unsafe { std::mem::transmute(install) };
        let set_app_data_dir: SetAppDataDir = unsafe { std::mem::transmute(set_app_data_dir) };
        let app_data_dir = CString::new(app_data_dir)?;
        // Only records the system-provided path. The backend checks ownership
        // and opens it under the final application UID, after specialization.
        if unsafe { set_app_data_dir(app_data_dir.as_ptr()) } != 0 {
            bail!("Invalid application storage directory");
        }
        let outcome = env
            .with_env(|env| -> anyhow::Result<i32> {
                if env.exception_check() {
                    bail!("Pending exception before runtime preparation");
                }
                let result = (|| -> anyhow::Result<i32> {
                    let real_sdk = env
                        .get_static_field(
                            jni_str!("android/os/Build$VERSION"),
                            jni_str!("SDK_INT"),
                            jni_sig!("I"),
                        )?
                        .i()?;
                    // This precedes all Java Build writes and property COW patches.
                    let status = unsafe { prepare(env.get_raw(), dex.as_ptr(), dex.len()) };
                    if status != 0 {
                        bail!("Runtime preparation failed at stage {status}");
                    }
                    Ok(real_sdk)
                })();
                if result.is_err() {
                    env.exception_clear();
                }
                result
            })
            .into_outcome();
        let sdk = match outcome {
            Outcome::Ok(sdk) => sdk,
            Outcome::Err(error) => return Err(error).context("Preparing resident backend"),
            Outcome::Panic(_) => bail!("Panic preparing resident backend"),
        };
        self.pending = Some((install, json, sdk));
        Ok(())
    }

    pub fn install(&mut self, env: &mut EnvUnowned) -> anyhow::Result<()> {
        let Some((install, json, sdk)) = self.pending.take() else {
            return Ok(());
        };
        match env
            .with_env(|env| -> anyhow::Result<()> {
                if env.exception_check() {
                    bail!("Pending exception before runtime installation");
                }
                let result = (|| -> anyhow::Result<()> {
                    let json = env.new_string(json)?;
                    let status = unsafe { install(env.get_raw(), json.as_raw(), sdk) };
                    if status != 0 {
                        bail!("Runtime installation failed at stage {status}");
                    }
                    Ok(())
                })();
                if result.is_err() {
                    env.exception_clear();
                }
                result
            })
            .into_outcome()
        {
            Outcome::Ok(()) => Ok(()),
            Outcome::Err(error) => Err(error).context("Installing resident backend"),
            Outcome::Panic(_) => bail!("Panic installing resident backend"),
        }
    }
}

use crate::{
    authenticated_frame,
    config::{DPI_MAX, DPI_MIN},
    framing::{read_frame, write_frame},
    global_android::{AndroidBackend, SESSION_DIR, boot_id, read_property},
    global_session::{Coordinator, Lease},
    process_identity::ProcessIdentity,
    session_policy::SessionSpec,
};
use anyhow::{Result, bail};
use log::{LevelFilter, error, info, warn};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::Write,
    os::unix::{fs::OpenOptionsExt, net::UnixStream},
    path::Path,
    sync::{
        OnceLock,
        mpsc::{self, SyncSender},
    },
    time::Duration,
};
use zygisk_api::api::{V4, ZygiskApi};

static WORKER: OnceLock<Option<SyncSender<Lease>>> = OnceLock::new();
fn worker() -> Result<&'static SyncSender<Lease>> {
    WORKER
        .get_or_init(|| {
            let (sender, receiver) = mpsc::sync_channel::<Lease>(512);
            std::thread::Builder::new()
                .name("df-global-session".into())
                .spawn(move || {
                    let owner = match ProcessIdentity::current() {
                        Ok(value) => value,
                        Err(_) => return,
                    };
                    let boot = match boot_id() {
                        Ok(value) => value,
                        Err(_) => return,
                    };
                    // Binder callbacks never perform root IO; polling also reaps clients
                    // and retries recovery when no foreground event occurs.
                    crate::fg_observer::spawn_fg_source(std::sync::Arc::new(|_| {}));
                    let mut state = Coordinator::default();
                    let mut last_error = String::new();
                    let mut last_summary = None;
                    loop {
                        match receiver.recv_timeout(Duration::from_millis(500)) {
                            Ok(lease) => {
                                if let Err(e) = state.register(lease) {
                                    warn!("Session rejected: {e}");
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                        }
                        for lease in receiver.try_iter().take(512) {
                            if let Err(e) = state.register(lease) {
                                warn!("Session rejected: {e}");
                            }
                        }
                        let result = (|| -> Result<()> {
                            let mut backend = AndroidBackend::open(Path::new(SESSION_DIR))?;
                            let module = Path::new("/data/adb/modules/device_faker_ext");
                            let enabled = module.join("module.prop").exists()
                                && !module.join("disable").exists()
                                && !module.join("remove").exists();
                            let ready = enabled
                                && crate::fg_observer::FG_READY
                                    .load(std::sync::atomic::Ordering::Acquire);
                            state.reconcile(
                                &mut backend,
                                owner,
                                &boot,
                                &crate::fg_observer::current_top(),
                                ready,
                            )
                        })();
                        let error = result.err().map(|e| e.to_string()).unwrap_or_default();
                        if error != last_error {
                            if !error.is_empty() {
                                error!("Global session: {error}");
                            }
                            last_error = error;
                        }
                        let summary = (state.count(), state.is_active(), state.conflicts);
                        if last_summary != Some(summary) {
                            info!(
                                "Global sessions: clients={}, active={}, conflict={}",
                                summary.0, summary.1, summary.2
                            );
                            last_summary = Some(summary);
                        }
                    }
                })
                .ok()
                .map(|_| sender)
        })
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("global session worker unavailable"))
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct WriteLogRequest {
    pub lines: Vec<String>,
}

pub fn spoof_system_props_via_companion(
    api: &mut ZygiskApi<V4>,
    prop_map: &HashMap<String, String>,
    explicit_props: &HashSet<String>,
    delete_props: &[String],
    package_name: &str,
    density: Option<u32>,
    debug: bool,
) -> Result<()> {
    if prop_map.is_empty() && delete_props.is_empty() && density.is_none() {
        return Ok(());
    }
    let request = CompanionRequest::Apply(ResetpropSessionRequest {
        pid: std::process::id(),
        props: prop_map.clone(),
        explicit_props: explicit_props.iter().cloned().collect(),
        delete_props: delete_props.to_vec(),
        package_name: package_name.to_string(),
        density,
        debug,
    });
    let response = send_companion_command(api, &request)?;
    if response.status != 0 {
        bail!(
            response
                .message
                .unwrap_or_else(|| "companion session rejected".to_string())
        );
    }
    Ok(())
}
pub fn send_companion_command(
    api: &mut ZygiskApi<V4>,
    request: &CompanionRequest,
) -> Result<CompanionResponse> {
    let payload = serde_json::to_vec(request)?;
    api.with_companion(|stream| -> Result<CompanionResponse> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        authenticated_frame::send(stream, &payload)?;
        Ok(serde_json::from_slice(&read_frame(stream)?)?)
    })
    .map_err(|e| anyhow::anyhow!("Failed to talk to companion: {e}"))?
}
pub fn handle_companion_request(stream: &mut UnixStream) {
    crate::file_logger::init();
    let result = (|| -> Result<Option<crate::profile_snapshot::Snapshot>> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let (peer, payload) = authenticated_frame::receive(stream)?;
        let request: CompanionRequest = serde_json::from_slice(&payload)?;
        match request {
            CompanionRequest::Profile(target) => {
                return crate::profile_broker::acquire(&target, peer.pid).map(Some);
            }
            CompanionRequest::Apply(mut request) => {
                let sender = worker()?;
                if request.pid != peer.pid {
                    bail!("session PID does not match authenticated sender");
                }
                if request
                    .density
                    .is_some_and(|dpi| !(DPI_MIN..=DPI_MAX).contains(&dpi))
                {
                    bail!("invalid session density");
                }
                if request.package_name.is_empty() || request.package_name.len() > 256 {
                    bail!("invalid session identity");
                }
                let process = ProcessIdentity::read(peer.pid)?
                    .ok_or_else(|| anyhow::anyhow!("session process exited"))?;
                sync_log_level(request.debug);
                let explicit: HashSet<&str> =
                    request.explicit_props.iter().map(String::as_str).collect();
                let mut absent = Vec::new();
                for key in request.props.keys() {
                    if crate::config::is_patch_only_key(key)
                        && !explicit.contains(key.as_str())
                        && read_property(key)?.is_none()
                    {
                        absent.push(key.clone());
                    }
                }
                for key in absent {
                    request.props.remove(&key);
                }
                sender
                    .try_send(Lease {
                        process,
                        package: request.package_name,
                        spec: SessionSpec::new(
                            request.props,
                            request.delete_props,
                            request.density,
                        ),
                    })
                    .map_err(|_| anyhow::anyhow!("global session queue unavailable/full"))?;
            }
            CompanionRequest::WriteLog(request) => {
                let _ = worker()?; // recovery also starts on a log-only request
                write_log_lines(request)?;
            }
        }
        Ok(None)
    })();
    let response = match result {
        Ok(profile) => CompanionResponse {
            profile,
            ..CompanionResponse::ok()
        },
        Err(error) => {
            warn!("Companion request rejected: {error}");
            CompanionResponse::err(error.to_string())
        }
    };
    if let Err(error) = write_companion_response(stream, &response) {
        warn!("Companion response failed: {error}");
    }
}
pub(crate) fn write_companion_response(
    stream: &mut UnixStream,
    response: &CompanionResponse,
) -> Result<()> {
    write_frame(stream, &serde_json::to_vec(response)?)?;
    Ok(())
}
pub(crate) fn sync_log_level(debug: bool) {
    crate::file_logger::set_level(if debug {
        LevelFilter::Debug
    } else {
        LevelFilter::Off
    });
    static BANNER: OnceLock<()> = OnceLock::new();
    if debug {
        BANNER.get_or_init(|| info!("device_faker {}", crate::build_ident()));
    }
}
fn write_log_lines(request: WriteLogRequest) -> Result<()> {
    if request.lines.is_empty() {
        return Ok(());
    }
    let path = Path::new("/data/adb/device_faker_ext/logs/device_faker.log");
    fs::create_dir_all(path.parent().expect("log parent"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    for line in request.lines {
        writeln!(file, "{line}")?;
    }
    file.flush()?;
    Ok(())
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct ResetpropSessionRequest {
    pid: u32,
    props: HashMap<String, String>,
    #[serde(default)]
    explicit_props: Vec<String>,
    delete_props: Vec<String>,
    package_name: String,
    #[serde(default)]
    density: Option<u32>,
    #[serde(default)]
    debug: bool,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "cmd", content = "payload", deny_unknown_fields)]
pub enum CompanionRequest {
    Profile(crate::profile_snapshot::Target),
    Apply(ResetpropSessionRequest),
    WriteLog(WriteLogRequest),
}
#[derive(Serialize, Deserialize, Debug)]
pub struct CompanionResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::profile_snapshot::Snapshot>,
    pub status: i32,
    pub message: Option<String>,
}
impl CompanionResponse {
    pub fn ok() -> Self {
        Self {
            profile: None,
            status: 0,
            message: None,
        }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            profile: None,
            status: -1,
            message: Some(msg.into()),
        }
    }
}

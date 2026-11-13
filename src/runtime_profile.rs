//! Immutable per-process inputs. Missing fields preserve the original API.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

/// Overrides for one logical SIM slot. Subscription IDs and physical ports are not slots.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SimProfile {
    pub imei: Option<String>,
    pub meid: Option<String>,
    pub imsi: Option<String>,
    pub phone_number: Option<String>,
    pub device_id: Option<String>,
    pub sim_serial: Option<String>,
    pub sim_operator: Option<String>,
    pub sim_operator_name: Option<String>,
    pub sim_country_iso: Option<String>,
    pub sim_state: Option<i32>,
    pub network_operator: Option<String>,
    pub network_operator_name: Option<String>,
    pub network_country_iso: Option<String>,
    pub network_type: Option<i32>,
    pub phone_type: Option<i32>,
}

impl SimProfile {
    fn validate(&self) -> Result<(), String> {
        RuntimeProfile {
            imei: self.imei.clone(),
            meid: self.meid.clone(),
            imsi: self.imsi.clone(),
            phone_number: self.phone_number.clone(),
            device_id: self.device_id.clone(),
            sim_serial: self.sim_serial.clone(),
            sim_operator: self.sim_operator.clone(),
            sim_operator_name: self.sim_operator_name.clone(),
            sim_country_iso: self.sim_country_iso.clone(),
            sim_state: self.sim_state,
            network_operator: self.network_operator.clone(),
            network_operator_name: self.network_operator_name.clone(),
            network_country_iso: self.network_country_iso.clone(),
            network_type: self.network_type,
            phone_type: self.phone_type,
            ..RuntimeProfile::default()
        }
        .validate()
    }
}

pub fn parse_gpu_version(value: &str) -> Option<(u8, u8)> {
    let version = ["OpenGL ES ", "OpenGL ES-CM ", "OpenGL ES-CL "]
        .into_iter()
        .find_map(|prefix| value.strip_prefix(prefix))?
        .split(' ')
        .next()?;
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    if major.len() != 1 || minor.len() != 1 {
        return None;
    }
    let pair = (major.parse::<u8>().ok()?, minor.parse::<u8>().ok()?);
    if let Some(release) = parts.next()
        && (release.is_empty() || !release.bytes().all(|v| v.is_ascii_digit()))
    {
        return None;
    }
    if parts.next().is_some() || !matches!(pair, (1, 0..=1) | (2, 0) | (3, 0..=2)) {
        return None;
    }
    Some(pair)
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RuntimeProfile {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sim_slots: BTreeMap<String, SimProfile>,
    pub imei: Option<String>,
    pub meid: Option<String>,
    pub imsi: Option<String>,
    pub phone_number: Option<String>,
    pub device_id: Option<String>,
    pub sim_serial: Option<String>,
    pub sim_operator: Option<String>,
    pub sim_operator_name: Option<String>,
    pub sim_country_iso: Option<String>,
    pub sim_state: Option<i32>,
    pub network_operator: Option<String>,
    pub network_operator_name: Option<String>,
    pub network_country_iso: Option<String>,
    pub network_type: Option<i32>,
    pub phone_type: Option<i32>,
    pub wifi_ssid: Option<String>,
    pub wifi_bssid: Option<String>,
    pub wifi_mac: Option<String>,
    pub local_ipv4: Option<String>,
    pub android_id: Option<String>,
    pub gsf_id: Option<String>,
    /// A vendor/SDK identifier must name its adapter; no universal Android UDID exists.
    pub udid_adapter: Option<String>,
    pub udid: Option<String>,
    pub gpu_vendor: Option<String>,
    pub gpu_renderer: Option<String>,
    pub gpu_version: Option<String>,
    pub gpu_extensions: Option<Vec<String>>,
    /// preserve (default), filter (real capability subset), experimental (query view only).
    pub gpu_capability_mode: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude: Option<f64>,
    pub accuracy: Option<f32>,
    pub cpu_name: Option<String>,
    pub cpu_hardware: Option<String>,
    pub cpu_cores: Option<u32>,
}

impl RuntimeProfile {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        for (slot, profile) in &self.sim_slots {
            if slot.len() != 1 || !matches!(slot.as_bytes()[0], b'0'..=b'7') {
                return Err("runtime.sim_slots requires logical slot keys 0..=7".into());
            }
            profile
                .validate()
                .map_err(|error| format!("runtime.sim_slots.{slot}: {error}"))?;
        }
        // Stable names in diagnostics; never print supplied identifiers.
        for (name, value) in [
            ("imei", &self.imei),
            ("meid", &self.meid),
            ("imsi", &self.imsi),
            ("phone_number", &self.phone_number),
            ("device_id", &self.device_id),
            ("sim_serial", &self.sim_serial),
            ("sim_operator", &self.sim_operator),
            ("sim_operator_name", &self.sim_operator_name),
            ("sim_country_iso", &self.sim_country_iso),
            ("network_operator", &self.network_operator),
            ("network_operator_name", &self.network_operator_name),
            ("network_country_iso", &self.network_country_iso),
            ("wifi_ssid", &self.wifi_ssid),
            ("wifi_bssid", &self.wifi_bssid),
            ("wifi_mac", &self.wifi_mac),
            ("local_ipv4", &self.local_ipv4),
            ("android_id", &self.android_id),
            ("gsf_id", &self.gsf_id),
            ("udid_adapter", &self.udid_adapter),
            ("udid", &self.udid),
            ("gpu_vendor", &self.gpu_vendor),
            ("gpu_renderer", &self.gpu_renderer),
            ("gpu_version", &self.gpu_version),
            ("gpu_capability_mode", &self.gpu_capability_mode),
            ("cpu_name", &self.cpu_name),
            ("cpu_hardware", &self.cpu_hardware),
        ] {
            if value
                .as_ref()
                .is_some_and(|s| s.len() > 4096 || s.contains('\0'))
            {
                return Err(format!("runtime.{name} exceeds 4096 bytes or contains NUL"));
            }
        }
        for (name, value, min, max) in [
            ("imei", &self.imei, 15, 15),
            ("imsi", &self.imsi, 5, 15),
            ("sim_serial", &self.sim_serial, 18, 22),
            ("sim_operator", &self.sim_operator, 5, 6),
            ("network_operator", &self.network_operator, 5, 6),
        ] {
            if value.as_ref().is_some_and(|s| {
                !(min..=max).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_digit())
            }) {
                return Err(format!(
                    "runtime.{name} must contain {min}..={max} decimal digits"
                ));
            }
        }
        for (name, value, len) in [
            ("meid", &self.meid, 14),
            ("android_id", &self.android_id, 16),
        ] {
            if value
                .as_ref()
                .is_some_and(|s| s.len() != len || !s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(format!("runtime.{name} must contain {len} hex digits"));
            }
        }
        for (name, value) in [
            ("wifi_mac", &self.wifi_mac),
            ("wifi_bssid", &self.wifi_bssid),
        ] {
            if value.as_ref().is_some_and(|s| {
                s.len() != 17
                    || !s
                        .split(':')
                        .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
            }) {
                return Err(format!(
                    "runtime.{name} must be a colon-separated MAC address"
                ));
            }
        }
        if self
            .local_ipv4
            .as_ref()
            .is_some_and(|s| s.parse::<Ipv4Addr>().is_err())
        {
            return Err("runtime.local_ipv4 must be an IPv4 address".into());
        }
        if self.gsf_id.as_ref().is_some_and(|s| {
            s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || s.parse::<u64>().is_err()
        }) {
            return Err("runtime.gsf_id must be an unsigned decimal 64-bit value".into());
        }
        for (name, value) in [
            ("sim_country_iso", &self.sim_country_iso),
            ("network_country_iso", &self.network_country_iso),
        ] {
            if value
                .as_ref()
                .is_some_and(|s| s.len() != 2 || !s.bytes().all(|b| b.is_ascii_lowercase()))
            {
                return Err(format!(
                    "runtime.{name} must be a lowercase two-letter country code"
                ));
            }
        }
        if self.network_type.is_some_and(|v| !(0..=20).contains(&v))
            || self.phone_type.is_some_and(|v| !(0..=3).contains(&v))
            || self.sim_state.is_some_and(|v| !(0..=11).contains(&v))
        {
            return Err("runtime telephony enum is outside the supported Android range".into());
        }
        if self.wifi_ssid.as_ref().is_some_and(|s| s.len() > 32) {
            return Err("runtime.wifi_ssid exceeds 32 UTF-8 bytes".into());
        }
        if self.cpu_cores.is_some_and(|v| !(1..=256).contains(&v)) {
            return Err("runtime.cpu_cores must be in 1..=256".into());
        }
        for (key, value) in [
            ("cpu_name", &self.cpu_name),
            ("cpu_hardware", &self.cpu_hardware),
        ] {
            if value
                .as_ref()
                .is_some_and(|s| s.len() > 256 || s.bytes().any(|b| b < 32 || b == 127))
            {
                return Err(format!(
                    "runtime.{key} must be a single line of at most 256 UTF-8 bytes without control characters"
                ));
            }
        }
        if self.latitude.is_some() != self.longitude.is_some()
            || self
                .latitude
                .is_some_and(|v| !v.is_finite() || !(-90.0..=90.0).contains(&v))
            || self
                .longitude
                .is_some_and(|v| !v.is_finite() || !(-180.0..=180.0).contains(&v))
            || self.altitude.is_some_and(|v| !v.is_finite())
            || self.accuracy.is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return Err(
                "runtime location needs a finite latitude/longitude pair and positive accuracy"
                    .into(),
            );
        }
        if (self.altitude.is_some() || self.accuracy.is_some()) && self.latitude.is_none() {
            return Err("runtime altitude/accuracy requires latitude and longitude".into());
        }
        if self.udid.is_some() != self.udid_adapter.is_some()
            || self.udid_adapter.as_ref().is_some_and(|s| s.is_empty())
        {
            return Err("runtime.udid requires an explicit udid_adapter".into());
        }
        let mode = self.gpu_capability_mode.as_deref().unwrap_or("preserve");
        if !matches!(mode, "preserve" | "filter" | "experimental") {
            return Err(
                "runtime.gpu_capability_mode must be preserve, filter or experimental".into(),
            );
        }
        if (self.gpu_version.is_some() || self.gpu_extensions.is_some()) && mode == "preserve" {
            return Err(
                "GPU version/extensions require explicit filter or experimental mode".into(),
            );
        }
        if self
            .gpu_version
            .as_deref()
            .is_some_and(|value| parse_gpu_version(value).is_none())
        {
            return Err("runtime.gpu_version must be a supported OpenGL ES version string".into());
        }
        if let Some(extensions) = &self.gpu_extensions {
            if extensions.len() > 512
                || extensions.iter().any(|s| {
                    s.len() > 256
                        || s.len() <= 3
                        || !s.starts_with("GL_")
                        || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
            {
                return Err(
                    "runtime.gpu_extensions must contain at most 512 GL extension names".into(),
                );
            }
            let unique: std::collections::HashSet<_> = extensions.iter().collect();
            if unique.len() != extensions.len() {
                return Err("runtime.gpu_extensions contains duplicates".into());
            }
        }
        Ok(())
    }
}

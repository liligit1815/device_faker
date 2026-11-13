//! Java Build values are derived from the final property map, never a second precedence rule.
use std::collections::HashMap;

pub const BUILD_STRINGS: &[(&str, &str)] = &[
    ("MANUFACTURER", "ro.product.manufacturer"),
    ("BRAND", "ro.product.brand"),
    ("MODEL", "ro.product.model"),
    ("DEVICE", "ro.product.device"),
    ("PRODUCT", "ro.product.name"),
    ("HARDWARE", "ro.hardware"),
    ("BOARD", "ro.product.board"),
    ("SOC_MODEL", "ro.soc.model"),
    ("FINGERPRINT", "ro.build.fingerprint"),
    ("ID", "ro.build.id"),
    ("DISPLAY", "ro.build.display.id"),
    ("TYPE", "ro.build.type"),
    ("TAGS", "ro.build.tags"),
];
pub const VERSION_STRINGS: &[(&str, &str)] = &[
    ("RELEASE", "ro.build.version.release"),
    ("INCREMENTAL", "ro.build.version.incremental"),
    ("SECURITY_PATCH", "ro.build.version.security_patch"),
    ("SDK", "ro.build.version.sdk"),
];

pub fn sdk_int(properties: &HashMap<String, String>) -> Result<Option<i32>, &'static str> {
    properties
        .get("ro.build.version.sdk")
        .map(|value| {
            value
                .parse::<i32>()
                .ok()
                .filter(|value| *value > 0)
                .ok_or("ro.build.version.sdk must be a positive Java integer")
        })
        .transpose()
}

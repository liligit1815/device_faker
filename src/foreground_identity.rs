//! Preserve Android user identity when translating foreground UIDs and windows.
use std::collections::HashMap;

pub type PackageMap = HashMap<i32, Vec<String>>;
const PER_USER_RANGE: i32 = 100_000;

pub fn parse_packages(content: &str) -> PackageMap {
    let mut result: PackageMap = HashMap::new();
    for line in content.lines() {
        let mut words = line.split_whitespace();
        let (Some(package), Some(uid)) = (words.next(), words.next()) else {
            continue;
        };
        let Ok(uid) = uid.parse::<i32>() else {
            continue;
        };
        if uid < 0 {
            continue;
        }
        let packages = result.entry(uid % PER_USER_RANGE).or_default();
        if !packages.iter().any(|p| p == package) {
            packages.push(package.to_owned());
        }
    }
    result
}

pub fn packages_for_uid(packages: &PackageMap, uid: i32) -> Vec<String> {
    if uid < 0 {
        return Vec::new();
    }
    packages
        .get(&(uid % PER_USER_RANGE))
        .into_iter()
        .flatten()
        .map(|package| format!("{package}@{}", uid / PER_USER_RANGE))
        .collect()
}

pub fn parse_window_target(value: &str) -> Option<String> {
    let words: Vec<_> = value.split_whitespace().collect();
    let user = words
        .iter()
        .find_map(|word| word.strip_prefix('u')?.parse::<u32>().ok())?;
    let package = words.iter().find_map(|word| {
        let (package, _) = word.split_once('/')?;
        (!package.is_empty() && package.contains('.') && !package.contains(['{', '}']))
            .then_some(package)
    })?;
    Some(format!("{package}@{user}"))
}

//! Bootstrap UID observations without mistaking registration for an initial
//! snapshot. Unknown/truncated OEM dump formats must suspend global mutation.
use anyhow::{Result, bail, ensure};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UidState {
    pub seq: i64,
    pub top: bool,
}
#[derive(Default)]
pub struct UidStates {
    states: HashMap<i32, UidState>,
    gone_before_seed: HashSet<i32>,
    pub seeded: bool,
}
impl UidStates {
    pub fn update(&mut self, uid: i32, state: UidState) {
        if self.states.get(&uid).is_none_or(|old| state.seq > old.seq) {
            self.gone_before_seed.remove(&uid);
            self.states.insert(uid, state);
        }
    }
    pub fn gone(&mut self, uid: i32) {
        if let Some(state) = self.states.get_mut(&uid) {
            state.top = false;
        }
        if !self.seeded {
            self.gone_before_seed.insert(uid);
        }
    }
    pub fn seed(&mut self, snapshot: HashMap<i32, UidState>) -> Result<()> {
        // Gone has no sequence. A UID still in the snapshot may have restarted;
        // retry instead of excluding a potentially visible reincarnated UID.
        ensure!(
            !self
                .gone_before_seed
                .iter()
                .any(|uid| snapshot.contains_key(uid)),
            "UID died/restarted during foreground snapshot"
        );
        for (uid, state) in snapshot {
            if !self.gone_before_seed.contains(&uid)
                && self
                    .states
                    .get(&uid)
                    .is_none_or(|pending| state.seq > pending.seq)
            {
                self.states.insert(uid, state);
            }
        }
        self.gone_before_seed.clear();
        self.seeded = true;
        Ok(())
    }
    pub fn top(&self) -> Vec<i32> {
        self.states
            .iter()
            .filter_map(|(uid, state)| state.top.then_some(*uid))
            .collect()
    }
}

/// Inverse of AOSP UserHandle.formatUid, including secondary users and isolated
/// UIDs. Checked arithmetic rejects corrupt identifiers instead of wrapping.
fn uid(value: &str) -> Option<i32> {
    if let Some(value) = value.strip_prefix('u') {
        let split = value.find(|c: char| !c.is_ascii_digit())?;
        let user: i32 = value[..split].parse().ok()?;
        let rest = &value[split..];
        let (offset, number) = if let Some(v) = rest.strip_prefix("ai") {
            (90000, v)
        } else if let Some(v) = rest.strip_prefix('i') {
            (99000, v)
        } else if let Some(v) = rest.strip_prefix('a') {
            (10000, v)
        } else {
            (0, rest.strip_prefix('s')?)
        };
        let number: i32 = number.parse().ok()?;
        let app = number.checked_add(offset)?;
        if number < 0 || !(0..100000).contains(&app) {
            return None;
        }
        user.checked_mul(100000)?.checked_add(app)
    } else {
        value.parse::<i32>().ok().filter(|uid| *uid >= 0)
    }
}
pub fn parse(text: &str) -> Result<HashMap<i32, UidState>> {
    let mut lines = text.lines().skip_while(|line| line.trim() != "UID states:");
    ensure!(lines.next().is_some(), "missing UID states section");
    let mut states = HashMap::new();
    let mut ended = false;
    while let Some(line) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }
        // A subsequent section establishes that the UID list wasn't truncated.
        if line.starts_with("  ") && !line.starts_with("    ") {
            ended = true;
            break;
        }
        let Some(record) = line.trim().strip_prefix("UID ") else {
            ensure!(
                line.trim().starts_with("proc="),
                "unknown UID section content"
            );
            continue;
        };
        let Some((identity, details)) = record.split_once(": UidRecord{") else {
            bail!("unknown UID record");
        };
        let uid = uid(identity).ok_or_else(|| anyhow::anyhow!("invalid UID encoding"))?;
        let seq: i64 = details
            .split_once("seq(")
            .and_then(|(_, rest)| rest.split_once(','))
            .ok_or_else(|| anyhow::anyhow!("missing UID sequence"))?
            .0
            .parse()?;
        ensure!(seq >= 0, "negative UID sequence");
        let state: i32 = lines
            .next()
            .and_then(|line| line.trim().strip_prefix("curProcState="))
            .and_then(|s| s.split_whitespace().next())
            .ok_or_else(|| anyhow::anyhow!("missing UID state"))?
            .parse()?;
        ensure!((0..=20).contains(&state), "unknown UID state");
        ensure!(
            states
                .insert(
                    uid,
                    UidState {
                        seq,
                        top: state == 2
                    }
                )
                .is_none(),
            "duplicate UID record"
        );
    }
    ensure!(ended && !states.is_empty(), "incomplete UID snapshot");
    Ok(states)
}

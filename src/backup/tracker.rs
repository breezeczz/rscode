// WorkingCopyBackupTracker.getBackupScheduleDelay and NativeWorkingCopyBackupTracker.shouldBackupBeforeShutdown.
use std::time::Duration;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HotExit {
    Off,
    #[default]
    OnExit,
    OnExitAndWindowClose,
}
impl HotExit {
    pub fn setting(s: Option<&str>) -> Self {
        match s {
            Some("off") => Self::Off,
            Some("onExitAndWindowClose") => Self::OnExitAndWindowClose,
            _ => Self::OnExit,
        }
    }
    pub fn backup_on(
        self,
        reason: Shutdown,
        folder: bool,
        windows: usize,
        scratchpad: bool,
    ) -> bool {
        if self == Self::Off {
            return false;
        }
        match reason {
            Shutdown::Quit | Shutdown::Reload => true,
            Shutdown::Close => {
                windows <= 1 || folder && (self == Self::OnExitAndWindowClose || scratchpad)
            }
            Shutdown::Load => folder && (self == Self::OnExitAndWindowClose || scratchpad),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shutdown {
    Close,
    Quit,
    Reload,
    Load,
}
pub fn dirty_editors<'a>(
    groups: impl IntoIterator<Item = &'a [usize]>,
    mut eligible: impl FnMut(usize) -> bool,
) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    groups
        .into_iter()
        .flatten()
        .copied()
        .filter(|&id| eligible(id) && seen.insert(id))
        .collect()
}
pub fn schedule_delay(untitled: bool, short_auto_save: bool, overridden: Option<u64>) -> Duration {
    Duration::from_millis(overridden.unwrap_or(if !untitled && short_auto_save {
        2000
    } else {
        1000
    }))
}

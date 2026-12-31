//! Progress of a series and anti-regression rule.
//!
//! The old Teto never moves a list's progress backward: if MAL indicates 12 episodes and detection
//! reports 11, nothing is sent. This rule is independent of the services and is tested without
//! network; it is therefore implemented from the base.
//!
//! Progress is a seen episode number, not a percentage: it is the granularity common to MAL,
//! AniList and Nautiljon.

use std::fmt;

/// Strictly positive episode number.
///
/// Zero does not exist in the tracking services: it means "nothing seen", which is represented by
/// the absence of a value (`Option`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EpisodeNumber(u32);

impl EpisodeNumber {
    /// First episode of a series.
    pub const FIRST: EpisodeNumber = EpisodeNumber(1);

    /// Builds an episode number. Returns `None` for zero.
    pub const fn new(value: u32) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }

    /// Numeric value (always >= 1).
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Next number, `None` on overflow (never in practice).
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

impl fmt::Display for EpisodeNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What a synchronization should do for a detected episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncPlan {
    /// The episode is already covered by the list: send nothing.
    AlreadyUpToDate,
    /// Send the progress up to `to`.
    Advance {
        from: Option<EpisodeNumber>,
        to: EpisodeNumber,
    },
}

impl SyncPlan {
    /// True if the plan requires a network call.
    pub fn is_change(self) -> bool {
        matches!(self, SyncPlan::Advance { .. })
    }
}

/// Known progress of a series, as seen by Teto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WatchProgress {
    last_seen: Option<EpisodeNumber>,
}

impl WatchProgress {
    /// No known episode.
    pub const DEFAULT: WatchProgress = WatchProgress { last_seen: None };

    /// Progress already initialized.
    pub fn from_episode(episode: EpisodeNumber) -> Self {
        Self {
            last_seen: Some(episode),
        }
    }

    /// Last known episode, if the series has started.
    pub fn last_seen(self) -> Option<EpisodeNumber> {
        self.last_seen
    }

    /// Decides what to do for a detected episode.
    ///
    /// Never goes backward: an earlier or equal episode produces [`SyncPlan::AlreadyUpToDate`].
    pub fn plan_sync(self, detected: EpisodeNumber) -> SyncPlan {
        match self.last_seen {
            Some(known) if detected <= known => SyncPlan::AlreadyUpToDate,
            from => SyncPlan::Advance { from, to: detected },
        }
    }

    /// Applies a chosen plan and returns the resulting progress.
    pub fn applied(self, plan: SyncPlan) -> Self {
        match plan {
            SyncPlan::AlreadyUpToDate => self,
            SyncPlan::Advance { to, .. } => Self {
                last_seen: Some(to),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(value: u32) -> EpisodeNumber {
        EpisodeNumber::new(value).expect("a valid episode")
    }

    #[test]
    fn first_episode_is_valid() {
        assert_eq!(EpisodeNumber::new(1), Some(EpisodeNumber::FIRST));
        assert_eq!(EpisodeNumber::FIRST.get(), 1);
    }

    #[test]
    fn zero_is_not_a_valid_episode() {
        assert_eq!(EpisodeNumber::new(0), None);
    }

    #[test]
    fn fresh_series_advances() {
        let plan = WatchProgress::DEFAULT.plan_sync(ep(3));
        assert_eq!(
            plan,
            SyncPlan::Advance {
                from: None,
                to: ep(3)
            }
        );
        assert!(plan.is_change());
        assert_eq!(
            WatchProgress::DEFAULT.applied(plan).last_seen(),
            Some(ep(3))
        );
    }

    #[test]
    fn later_episode_advances() {
        let progress = WatchProgress::from_episode(ep(4));
        let plan = progress.plan_sync(ep(5));
        assert_eq!(
            plan,
            SyncPlan::Advance {
                from: Some(ep(4)),
                to: ep(5)
            }
        );
        assert_eq!(progress.applied(plan).last_seen(), Some(ep(5)));
    }

    #[test]
    fn same_episode_is_up_to_date() {
        let progress = WatchProgress::from_episode(ep(7));
        let plan = progress.plan_sync(ep(7));
        assert_eq!(plan, SyncPlan::AlreadyUpToDate);
        assert!(!plan.is_change());
        assert_eq!(progress.applied(plan), progress);
    }

    #[test]
    fn earlier_episode_never_regresses() {
        let progress = WatchProgress::from_episode(ep(12));
        let plan = progress.plan_sync(ep(11));
        assert_eq!(plan, SyncPlan::AlreadyUpToDate);
        assert_eq!(progress.applied(plan).last_seen(), Some(ep(12)));
    }

    #[test]
    fn next_episode_does_not_overflow() {
        let max = EpisodeNumber::new(u32::MAX).expect("valid");
        assert_eq!(max.next(), None);
    }
}

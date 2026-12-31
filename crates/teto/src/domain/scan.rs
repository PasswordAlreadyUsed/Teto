//! Detection settings: frequency of readings and viewing thresholds.
//!
//! Global values serve all sources; each source (Jellyfin or a site) may replace one or several of
//! them, and inherits the others.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Bounds of the interval between two readings, in seconds.
pub const POLL_SECS: std::ops::RangeInclusive<u32> = 2..=60;
/// Bound of the minimum watched percentage; 0 = criterion disabled.
pub const PERCENT_MAX: u32 = 100;
/// Bound of the minimum watched duration, in minutes; 0 = criterion disabled.
pub const MINUTES_MAX: u32 = 240;

/// Share of the work beyond which a minimum duration no longer requires anything: an episode of
/// three minutes must be able to count with a minimum of ten.
const WHOLE: f64 = 0.9;

/// What a site requires, as long as it has no duration of its own, from a page that does not say
/// where its video is: five minutes. When it does say, only the percentage counts.
const SITE_MINUTES: u32 = 5;

/// The values applied to a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanValues {
    pub poll_secs: u32,
    pub min_percent: u32,
    pub min_minutes: u32,
    /// True if the duration is used only for lack of knowing the progress. Not saved: it is what a
    /// site inherits.
    #[serde(skip)]
    pub percent_first: bool,
}

impl Default for ScanValues {
    fn default() -> Self {
        Self {
            poll_secs: 5,
            min_percent: 80,
            min_minutes: 10,
            percent_first: false,
        }
    }
}

impl ScanValues {
    /// The values brought back within their bounds, for a file edited by hand.
    pub fn bounded(self) -> Self {
        Self {
            poll_secs: self.poll_secs.clamp(*POLL_SECS.start(), *POLL_SECS.end()),
            min_percent: self.min_percent.min(PERCENT_MAX),
            min_minutes: self.min_minutes.min(MINUTES_MAX),
            ..self
        }
    }

    /// What a tracking site inherits, when `self` is the global values: the frequency of readings
    /// and the percentage, and a duration for pages whose video says nothing.
    pub fn for_sites(self) -> Self {
        Self {
            min_minutes: SITE_MINUTES,
            percent_first: true,
            ..self
        }
    }

    pub fn interval(self) -> Duration {
        Duration::from_secs(u64::from(self.bounded().poll_secs))
    }

    /// True if a reading counts as watched.
    ///
    /// Each enabled criterion must be met as soon as it can be measured. The percentage requires a
    /// progression; the duration is always measurable, by the position in the work or by `watched`,
    /// the observed reading time. If no enabled criterion is measurable, the reading does not
    /// count: nothing proves it was watched. Without any criterion, it counts right away.
    pub fn counts(self, viewing: Viewed) -> bool {
        let values = self.bounded();
        let percent = f64::from(values.min_percent) / 100.;
        let minutes = f64::from(values.min_minutes) * 60.;
        if percent == 0. && minutes == 0. {
            return true;
        }
        let mut measured = false;
        if percent > 0.
            && let Some(progress) = viewing.progress
        {
            measured = true;
            if progress < percent {
                return false;
            }
            if values.percent_first {
                return true;
            }
        }
        if minutes > 0. {
            measured = true;
            let position = viewing.progress.zip(viewing.duration_secs);
            let seen = position
                .map_or(0., |(progress, duration)| progress * duration)
                .max(viewing.watched.as_secs_f64());
            let needed = viewing
                .duration_secs
                .map_or(minutes, |duration| minutes.min(duration * WHOLE));
            if seen < needed {
                return false;
            }
        }
        measured
    }
}

/// What is known about a reading when judging whether it counts.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Viewed {
    /// Progression in `[0, 1]`, if the source gives it.
    pub progress: Option<f64>,
    pub duration_secs: Option<f64>,
    /// Observed reading time since the start of the session.
    pub watched: Duration,
}

/// What a source replaces; `None` inherits the global value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_secs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_percent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_minutes: Option<u32>,
}

impl ScanOverrides {
    /// The values of the source: its own, completed by `defaults`.
    pub fn over(self, defaults: ScanValues) -> ScanValues {
        ScanValues {
            poll_secs: self.poll_secs.unwrap_or(defaults.poll_secs),
            min_percent: self.min_percent.unwrap_or(defaults.min_percent),
            min_minutes: self.min_minutes.unwrap_or(defaults.min_minutes),
            // A duration that the user asks for is asked for.
            percent_first: defaults.percent_first && self.min_minutes.is_none(),
        }
        .bounded()
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(progress: f64, minutes: f64) -> Viewed {
        Viewed {
            progress: Some(progress),
            duration_secs: Some(minutes * 60.),
            watched: Duration::ZERO,
        }
    }

    fn open_for(minutes: u64) -> Viewed {
        Viewed {
            watched: Duration::from_secs(minutes * 60),
            ..Viewed::default()
        }
    }

    fn values(min_percent: u32, min_minutes: u32) -> ScanValues {
        ScanValues {
            min_percent,
            min_minutes,
            ..ScanValues::default()
        }
    }

    #[test]
    fn every_measurable_criterion_has_to_be_met() {
        let both = values(80, 10);
        assert!(!both.counts(at(0.79, 24.)));
        assert!(both.counts(at(0.8, 24.)));
        // A film is not watched after ten minutes of it.
        assert!(!both.counts(at(0.1, 120.)));
        // A short episode counts although it lasts less than the minimum.
        assert!(both.counts(at(0.95, 3.)));
        assert!(!both.counts(at(0.85, 3.)));
    }

    #[test]
    fn without_a_progress_only_the_time_can_count() {
        assert!(!values(80, 10).counts(open_for(9)));
        assert!(values(80, 10).counts(open_for(10)));
        // Nothing enabled can be measured: nothing proves it was watched.
        assert!(!values(80, 0).counts(open_for(200)));
        assert!(values(0, 0).counts(open_for(0)));
    }

    #[test]
    fn a_site_counts_by_its_progress_and_by_time_only_when_it_tells_none() {
        let site = values(80, 10).for_sites();
        assert!(!site.counts(open_for(4)));
        assert!(site.counts(open_for(5)));
        // However long the page was open, its video says how far it went.
        let watched = |progress| Viewed {
            watched: Duration::from_secs(40 * 60),
            ..at(progress, 24.)
        };
        assert!(!site.counts(watched(0.79)));
        assert!(site.counts(watched(0.8)));
        assert!(site.counts(at(0.9, 3.)), "a short one as well");
        // Its own values still come first.
        let own = |min_percent, min_minutes| {
            let own = ScanOverrides {
                min_percent,
                min_minutes,
                ..ScanOverrides::default()
            };
            own.over(site)
        };
        assert!(own(None, Some(2)).counts(open_for(2)));
        assert!(own(Some(50), None).counts(at(0.5, 24.)));
        // Both, when the user asks for both.
        assert!(!own(None, Some(22)).counts(at(0.85, 24.)));
        assert!(own(None, Some(22)).counts(at(0.95, 24.)));
        // Without a percentage, time counts whatever the video says.
        assert!(own(Some(0), None).counts(at(0.21, 24.)));
    }

    #[test]
    fn a_source_overrides_one_value_and_inherits_the_others() {
        let own = ScanOverrides {
            min_percent: Some(50),
            ..ScanOverrides::default()
        };
        let defaults = ScanValues {
            poll_secs: 20,
            ..ScanValues::default()
        };
        let merged = own.over(defaults);
        assert_eq!((merged.poll_secs, merged.min_percent), (20, 50));
        assert!(!own.is_empty());

        let wild = ScanOverrides {
            poll_secs: Some(0),
            min_percent: Some(900),
            min_minutes: None,
        };
        let merged = wild.over(defaults);
        assert_eq!((merged.poll_secs, merged.min_percent), (2, 100));
    }
}

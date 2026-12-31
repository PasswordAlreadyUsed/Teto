use gpui::SharedString;

use crate::Sort;
use crate::time::clock;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Clock,
    Plain,
}

impl Unit {
    pub fn say(self, value: f32) -> SharedString {
        match self {
            Unit::Clock => clock(std::time::Duration::from_secs_f32(value.max(0.))),
            Unit::Plain => SharedString::from(format!("{}", value.round() as i64)),
        }
    }
}

#[derive(Clone)]
pub enum Filter {
    Range(RangeAxis),
    Flag(FlagAxis),
}

impl Filter {
    pub fn narrowed(&self) -> bool {
        match self {
            Self::Range(axis) => !axis.whole(),
            Self::Flag(axis) => axis.on,
        }
    }
}

pub enum FilterChange {
    Range(&'static str, (f32, f32)),
    Flag(&'static str, bool),
    Reset,
}

#[derive(Clone)]
pub struct RangeAxis {
    pub key: &'static str,
    pub label: SharedString,
    pub bounds: (f32, f32),
    pub value: (f32, f32),
    pub unit: Unit,
    pub values: Option<Vec<f32>>,
}

impl RangeAxis {
    pub fn span(&self) -> f32 {
        (self.bounds.1 - self.bounds.0).max(f32::EPSILON)
    }

    fn steps(&self) -> Option<&[f32]> {
        match self.values.as_deref() {
            Some(values) if values.len() > 1 => Some(values),
            _ => None,
        }
    }

    fn seat(&self, value: f32) -> f32 {
        let Some(steps) = self.steps() else {
            return ((value - self.bounds.0) / self.span()).clamp(0., 1.);
        };
        let last = (steps.len() - 1) as f32;
        steps
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (*a - value).abs().total_cmp(&(*b - value).abs()))
            .map(|(index, _)| index as f32 / last)
            .unwrap_or(0.)
    }

    pub fn share(&self) -> (f32, f32) {
        (self.seat(self.value.0), self.seat(self.value.1))
    }

    pub fn at(&self, share: (f32, f32)) -> (f32, f32) {
        let Some(steps) = self.steps() else {
            return (
                self.bounds.0 + share.0 * self.span(),
                self.bounds.0 + share.1 * self.span(),
            );
        };
        let last = steps.len() - 1;
        let pick = |share: f32| {
            let index = (share.clamp(0., 1.) * last as f32).round() as usize;
            steps[index.min(last)]
        };
        (pick(share.0), pick(share.1))
    }

    pub fn stops(&self) -> Vec<f32> {
        let Some(steps) = self.steps() else {
            return Vec::new();
        };
        let last = (steps.len() - 1) as f32;
        (0..steps.len()).map(|index| index as f32 / last).collect()
    }

    pub fn clamped(mut self) -> Self {
        self.value = (
            self.value.0.clamp(self.bounds.0, self.bounds.1),
            self.value.1.clamp(self.bounds.0, self.bounds.1),
        );
        self
    }

    pub fn whole(&self) -> bool {
        let (low, high) = self.share();
        low <= f32::EPSILON && high >= 1. - f32::EPSILON
    }
}

#[derive(Clone)]
pub struct FlagAxis {
    pub key: &'static str,
    pub label: SharedString,
    pub on: bool,
}

#[derive(Clone)]
pub struct SortAxis {
    pub key: &'static str,
    pub label: SharedString,
    pub order: Option<Sort>,
    /// Whether the order has a direction worth showing, which a shuffle has not.
    pub directed: bool,
}

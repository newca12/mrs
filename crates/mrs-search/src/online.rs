//! In-search control derived from the live given-clause trajectory.
//!
//! The pre-phase runs before search and only sees the input shape (plus an
//! optional bounded probe).  This module instead observes the search at fixed
//! work checkpoints and may redirect reversible scheduling controls while
//! retaining the same active proof state, ordering, and indexes.
//!
//! `observe` mode classifies a trajectory without changing it. `active` mode
//! additionally applies a bounded number of transitions with confirmation,
//! restoration hysteresis, and cooldown. The initial version deliberately
//! limits adaptation to LRS pruning, age/weight selection, and widening a
//! stalled set-of-support restriction. Changing the term ordering or enabled
//! inference rules in-place would invalidate assumptions used by the existing
//! indexes and proof state.

use crate::{LrsTuning, QueueType, SelectionStrategy};

/// Whether live trajectory control is disabled, report-only, or allowed to act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnlineControlMode {
    /// Preserve the configured search behaviour exactly.
    #[default]
    Disabled,
    /// Observe and classify the trajectory, but do not change the search.
    Observe,
    /// Apply bounded, reversible adaptations to the live search.
    Active,
}

impl OnlineControlMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "disabled" | "none" => Ok(Self::Disabled),
            "observe" | "report" | "report-only" => Ok(Self::Observe),
            "1" | "on" | "active" | "enabled" => Ok(Self::Active),
            other => Err(format!(
                "unknown MRS_ONLINE_CONTROL mode {other:?}; expected off, observe, or active"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "off",
            Self::Observe => "observe",
            Self::Active => "active",
        }
    }
}

/// Configuration for the live search controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlineControlConfig {
    pub mode: OnlineControlMode,
    /// Number of given-clause iterations per observation window.
    pub observation_interval: u64,
    /// Hard bound on applied transitions in one strategy worker.
    pub max_redirects: u64,
}

impl Default for OnlineControlConfig {
    fn default() -> Self {
        Self {
            mode: OnlineControlMode::Disabled,
            observation_interval: 100,
            max_redirects: 8,
        }
    }
}

impl OnlineControlConfig {
    pub fn enabled(mode: OnlineControlMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn is_enabled(self) -> bool {
        self.mode != OnlineControlMode::Disabled
    }

    pub fn is_active(self) -> bool {
        self.mode == OnlineControlMode::Active
    }
}

/// Coarse live-search diagnosis. The value is deliberately not a promise that
/// the current branch of the proof space is good or bad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnlineRegime {
    #[default]
    Healthy,
    /// Passive work is accumulating faster than selected work.
    Backlog,
    /// The passive set is growing at a rate likely to exhaust the run budget.
    Explosive,
    /// Most new work is immediately discarded or simplified away.
    Redundant,
    /// The selected set makes little or no progress over a full window.
    Stalled,
    /// A set-of-support restriction is accompanying zero productive work.
    SosStalled,
}

impl OnlineRegime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Backlog => "backlog",
            Self::Explosive => "explosive",
            Self::Redundant => "redundant",
            Self::Stalled => "stalled",
            Self::SosStalled => "sos_stalled",
        }
    }
}

/// A reversible control transition applied by the live controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnlineAction {
    TightenLrs,
    RestoreLrs,
    BiasAgeSelection,
    RestoreSelection,
    RelaxSos,
}

impl OnlineAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TightenLrs => "tighten_lrs",
            Self::RestoreLrs => "restore_lrs",
            Self::BiasAgeSelection => "bias_age_selection",
            Self::RestoreSelection => "restore_selection",
            Self::RelaxSos => "relax_sos",
        }
    }
}

/// Counters describing one fixed-work observation window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnlineMetrics {
    pub iterations: u64,
    pub processed: u64,
    pub generated: u64,
    pub forward_subsumed: u64,
    pub backward_deleted: u64,
    pub weight_discarded: u64,
    pub passive_before: usize,
    pub passive_after: usize,
}

impl OnlineMetrics {
    /// Diagnose a window using only fixed-work and queue-size evidence.
    /// Wall-clock throughput is intentionally absent: it is host-sensitive and
    /// can already be handled by the normal LRS wall-clock target calculation.
    pub fn regime(self, sos_active: bool) -> OnlineRegime {
        let passive_growth = self.passive_after.saturating_sub(self.passive_before) as u64;
        if sos_active && self.generated == 0 && self.iterations > 0 {
            return OnlineRegime::SosStalled;
        }
        if self.passive_after >= 4_000
            && ((self.processed > 0 && passive_growth >= self.processed.saturating_mul(4))
                || (self.generated > 0 && self.generated >= self.processed.saturating_mul(8)))
        {
            return OnlineRegime::Explosive;
        }
        if self.passive_after >= 2_000
            && (passive_growth > 0
                || (self.generated > 0 && self.generated >= self.processed.saturating_mul(2)))
        {
            return OnlineRegime::Backlog;
        }
        if self.generated == 0 && self.iterations > 0 {
            return OnlineRegime::Stalled;
        }
        if (self.processed > 0 && self.forward_subsumed >= self.processed.saturating_mul(2))
            || (self.weight_discarded > 0
                && self.weight_discarded >= self.generated.max(1).saturating_mul(2))
            || (self.backward_deleted > 0
                && self.backward_deleted >= self.processed.max(1).saturating_mul(2))
        {
            return OnlineRegime::Redundant;
        }
        OnlineRegime::Healthy
    }
}

/// One applied transition retained in run telemetry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineEvent {
    pub iteration: u64,
    pub regime: OnlineRegime,
    pub action: OnlineAction,
    pub metrics: OnlineMetrics,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Snapshot {
    iteration: u64,
    processed: u64,
    generated: u64,
    forward_subsumed: u64,
    backward_deleted: u64,
    weight_discarded: u64,
    passive: usize,
}

impl Snapshot {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        iteration: u64,
        processed: u64,
        generated: u64,
        forward_subsumed: u64,
        backward_deleted: u64,
        weight_discarded: u64,
        passive: usize,
    ) -> Self {
        Self {
            iteration,
            processed,
            generated,
            forward_subsumed,
            backward_deleted,
            weight_discarded,
            passive,
        }
    }

    fn delta(self, previous: Self) -> OnlineMetrics {
        OnlineMetrics {
            iterations: self.iteration.saturating_sub(previous.iteration),
            processed: self.processed.saturating_sub(previous.processed),
            generated: self.generated.saturating_sub(previous.generated),
            forward_subsumed: self
                .forward_subsumed
                .saturating_sub(previous.forward_subsumed),
            backward_deleted: self
                .backward_deleted
                .saturating_sub(previous.backward_deleted),
            weight_discarded: self
                .weight_discarded
                .saturating_sub(previous.weight_discarded),
            passive_before: previous.passive,
            passive_after: self.passive,
        }
    }
}

pub(crate) struct OnlineObservation {
    pub(crate) regime: OnlineRegime,
    pub(crate) metrics: OnlineMetrics,
    pub(crate) event: Option<OnlineEvent>,
    pub(crate) lrs_tuning: LrsTuning,
    pub(crate) selection: SelectionStrategy,
    pub(crate) sos_depth: u32,
}

pub(crate) struct OnlineController {
    config: OnlineControlConfig,
    previous: Snapshot,
    base_lrs: LrsTuning,
    lrs_tuning: LrsTuning,
    lrs_level: u8,
    lrs_enabled: bool,
    base_selection: SelectionStrategy,
    selection: SelectionStrategy,
    selection_biased: bool,
    sos_depth: u32,
    pressure_streak: u8,
    stalled_streak: u8,
    healthy_streak: u8,
    redirects: u64,
    cooldown_windows: u8,
}

impl OnlineController {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        config: OnlineControlConfig,
        lrs_enabled: bool,
        lrs_tuning: LrsTuning,
        selection: SelectionStrategy,
        sos_depth: u32,
        initial: Snapshot,
    ) -> Option<Self> {
        if !config.is_enabled() {
            return None;
        }
        Some(Self {
            config,
            previous: initial,
            base_lrs: lrs_tuning,
            lrs_tuning,
            lrs_level: 0,
            lrs_enabled,
            base_selection: selection.clone(),
            selection,
            selection_biased: false,
            sos_depth,
            pressure_streak: 0,
            stalled_streak: 0,
            healthy_streak: 0,
            redirects: 0,
            cooldown_windows: 0,
        })
    }

    /// Observe one cumulative snapshot. `None` means the next fixed-work
    /// checkpoint has not been reached.
    pub(crate) fn observe(
        &mut self,
        current: Snapshot,
        current_sos_depth: u32,
    ) -> Option<OnlineObservation> {
        let interval = self.config.observation_interval.max(1);
        if current.iteration.saturating_sub(self.previous.iteration) < interval {
            return None;
        }
        self.sos_depth = current_sos_depth;
        let metrics = current.delta(self.previous);
        self.previous = current;
        let regime = metrics.regime(self.sos_depth < u32::MAX);

        self.update_streaks(regime);
        let event = if self.config.is_active()
            && self.redirects < self.config.max_redirects
            && self.cooldown_windows == 0
        {
            self.choose_action(current.iteration, regime, metrics)
        } else {
            self.cooldown_windows = self.cooldown_windows.saturating_sub(1);
            None
        };
        if event.is_some() {
            self.cooldown_windows = 1;
        }

        Some(OnlineObservation {
            regime,
            metrics,
            event,
            lrs_tuning: self.lrs_tuning,
            selection: self.selection.clone(),
            sos_depth: self.sos_depth,
        })
    }

    fn update_streaks(&mut self, regime: OnlineRegime) {
        match regime {
            OnlineRegime::Healthy => {
                self.healthy_streak = self.healthy_streak.saturating_add(1);
                self.pressure_streak = 0;
                self.stalled_streak = 0;
            }
            OnlineRegime::Backlog | OnlineRegime::Explosive => {
                self.pressure_streak = self.pressure_streak.saturating_add(1);
                self.healthy_streak = 0;
                self.stalled_streak = 0;
            }
            OnlineRegime::Redundant | OnlineRegime::Stalled | OnlineRegime::SosStalled => {
                self.stalled_streak = self.stalled_streak.saturating_add(1);
                self.healthy_streak = 0;
                self.pressure_streak = 0;
            }
        }
    }

    fn choose_action(
        &mut self,
        iteration: u64,
        regime: OnlineRegime,
        metrics: OnlineMetrics,
    ) -> Option<OnlineEvent> {
        let action = if regime == OnlineRegime::SosStalled && self.sos_depth < u32::MAX {
            self.sos_depth = u32::MAX;
            Some(OnlineAction::RelaxSos)
        } else if matches!(regime, OnlineRegime::Backlog | OnlineRegime::Explosive) {
            let required = if regime == OnlineRegime::Explosive {
                1
            } else {
                2
            };
            if self.pressure_streak >= required && self.lrs_enabled {
                let target = if regime == OnlineRegime::Explosive {
                    2
                } else {
                    self.lrs_level.max(1)
                };
                self.tighten_lrs(target).then_some(OnlineAction::TightenLrs)
            } else {
                None
            }
        } else if matches!(
            regime,
            OnlineRegime::Redundant | OnlineRegime::Stalled | OnlineRegime::SosStalled
        ) && self.stalled_streak >= 2
            && self.bias_selection()
        {
            Some(OnlineAction::BiasAgeSelection)
        } else if regime == OnlineRegime::Healthy && self.healthy_streak >= 3 {
            if self.selection_biased {
                self.selection = self.base_selection.clone();
                self.selection_biased = false;
                self.healthy_streak = 0;
                Some(OnlineAction::RestoreSelection)
            } else if self.lrs_level > 0 {
                let target = self.lrs_level - 1;
                self.lrs_tuning = tuned_lrs(self.base_lrs, target);
                self.lrs_level = target;
                self.healthy_streak = 0;
                Some(OnlineAction::RestoreLrs)
            } else {
                None
            }
        } else {
            None
        };

        let action = action?;
        self.redirects = self.redirects.saturating_add(1);
        Some(OnlineEvent {
            iteration,
            regime,
            action,
            metrics,
        })
    }

    fn tighten_lrs(&mut self, target: u8) -> bool {
        if target <= self.lrs_level {
            return false;
        }
        let tuning = tuned_lrs(self.base_lrs, target);
        if tuning == self.lrs_tuning {
            return false;
        }
        self.lrs_tuning = tuning;
        self.lrs_level = target;
        true
    }

    fn bias_selection(&mut self) -> bool {
        if self.selection_biased {
            return false;
        }
        let Some(selection) = age_biased_selection(&self.base_selection) else {
            return false;
        };
        if selection == self.selection {
            return false;
        }
        self.selection = selection;
        self.selection_biased = true;
        true
    }
}

fn tuned_lrs(base: LrsTuning, level: u8) -> LrsTuning {
    if level == 0 {
        return base;
    }
    if level == 1 {
        return LrsTuning {
            maintenance_interval: base.maintenance_interval.clamp(1, 50),
            target_floor: base.target_floor.min(2_000),
            active_threshold: base.active_threshold.min(5_000),
            prune_margin: base.prune_margin.min(500),
            memory_pressure_percent: base.memory_pressure_percent.min(75),
            unbounded_memory_threshold_mb: base.unbounded_memory_threshold_mb.min(1_024),
            age_reserve_percent: base.age_reserve_percent.max(10),
        };
    }
    LrsTuning {
        maintenance_interval: base.maintenance_interval.clamp(1, 25),
        target_floor: base.target_floor.min(1_000),
        active_threshold: base.active_threshold.min(2_500),
        prune_margin: base.prune_margin.min(250),
        memory_pressure_percent: base.memory_pressure_percent.min(60),
        unbounded_memory_threshold_mb: base.unbounded_memory_threshold_mb.min(768),
        age_reserve_percent: base.age_reserve_percent.max(10),
    }
}

fn age_biased_selection(base: &SelectionStrategy) -> Option<SelectionStrategy> {
    match base {
        SelectionStrategy::Fifo => None,
        SelectionStrategy::SmallestFirst => Some(SelectionStrategy::AgeWeight(4)),
        SelectionStrategy::AgeWeight(ratio) if *ratio > 2 => {
            Some(SelectionStrategy::AgeWeight((*ratio / 2).max(2)))
        }
        SelectionStrategy::GoalDirected(ratio) if *ratio > 2 => {
            Some(SelectionStrategy::GoalDirected((*ratio / 2).max(2)))
        }
        SelectionStrategy::MlGuided { ratio, alpha } if *ratio > 2 => {
            Some(SelectionStrategy::MlGuided {
                ratio: (*ratio / 2).max(2),
                alpha: *alpha,
            })
        }
        SelectionStrategy::MultiQueue(queues) => {
            let mut adapted = queues.clone();
            let non_age = queues
                .iter()
                .filter(|(queue, _)| *queue != QueueType::Age)
                .fold(0u64, |sum, (_, frequency)| {
                    sum.saturating_add(u64::from(*frequency))
                });
            let target = non_age.min(u64::from(u32::MAX).saturating_sub(non_age));
            if target == 0 {
                return None;
            }
            let target = target as u32;
            if let Some((_, frequency)) = adapted
                .iter_mut()
                .find(|(queue, _)| *queue == QueueType::Age)
            {
                if *frequency >= target {
                    return None;
                }
                *frequency = target;
            } else {
                adapted.push((QueueType::Age, target));
            }
            Some(SelectionStrategy::MultiQueue(adapted))
        }
        SelectionStrategy::AgeWeight(_)
        | SelectionStrategy::GoalDirected(_)
        | SelectionStrategy::MlGuided { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(iteration: u64, processed: u64, generated: u64, passive: usize) -> Snapshot {
        Snapshot::new(iteration, processed, generated, 0, 0, 0, passive)
    }

    #[test]
    fn multi_queue_age_bias_preserves_frequency_ceiling() {
        let selection = age_biased_selection(&SelectionStrategy::MultiQueue(vec![
            (QueueType::Age, 1),
            (QueueType::Weight, u32::MAX - 2),
        ]))
        .unwrap();
        let SelectionStrategy::MultiQueue(queues) = selection else {
            panic!("expected multi-queue selection")
        };
        assert!(
            queues
                .iter()
                .map(|(_, frequency)| u64::from(*frequency))
                .sum::<u64>()
                <= u64::from(u32::MAX)
        );
    }

    #[test]
    fn control_modes_are_explicit_and_parseable() {
        assert_eq!(
            OnlineControlMode::parse("0"),
            Ok(OnlineControlMode::Disabled)
        );
        assert_eq!(
            OnlineControlMode::parse("report-only"),
            Ok(OnlineControlMode::Observe)
        );
        assert_eq!(OnlineControlMode::parse("1"), Ok(OnlineControlMode::Active));
        assert!(OnlineControlMode::parse("sometimes").is_err());
    }

    #[test]
    fn classifier_distinguishes_backlog_redundancy_and_stall() {
        let backlog = OnlineMetrics {
            iterations: 100,
            processed: 100,
            generated: 1_000,
            passive_before: 500,
            passive_after: 4_500,
            ..OnlineMetrics::default()
        };
        assert_eq!(backlog.regime(false), OnlineRegime::Explosive);

        let redundant = OnlineMetrics {
            iterations: 100,
            processed: 100,
            generated: 20,
            forward_subsumed: 200,
            ..OnlineMetrics::default()
        };
        assert_eq!(redundant.regime(false), OnlineRegime::Redundant);

        let stalled = OnlineMetrics {
            iterations: 100,
            processed: 100,
            forward_subsumed: 10,
            ..OnlineMetrics::default()
        };
        assert_eq!(stalled.regime(false), OnlineRegime::Stalled);
        assert_eq!(stalled.regime(true), OnlineRegime::SosStalled);
    }

    #[test]
    fn active_controller_tightens_and_later_restores_lrs() {
        let base = LrsTuning::default();
        let mut controller = OnlineController::new(
            OnlineControlConfig {
                mode: OnlineControlMode::Active,
                observation_interval: 100,
                max_redirects: 8,
            },
            true,
            base,
            SelectionStrategy::AgeWeight(5),
            u32::MAX,
            snapshot(0, 0, 0, 100),
        )
        .unwrap();

        let pressure = controller
            .observe(snapshot(100, 100, 1_000, 5_000), u32::MAX)
            .unwrap();
        assert_eq!(pressure.regime, OnlineRegime::Explosive);
        assert_eq!(
            pressure.event.as_ref().unwrap().action,
            OnlineAction::TightenLrs
        );
        assert_eq!(pressure.lrs_tuning.maintenance_interval, 25);
        assert_eq!(pressure.lrs_tuning.target_floor, 1_000);

        for window in 2..=4 {
            let observation = controller
                .observe(
                    snapshot(window * 100, window * 100, 1_000 + window * 10, 100),
                    u32::MAX,
                )
                .unwrap();
            if window == 4 {
                assert_eq!(
                    observation.event.as_ref().unwrap().action,
                    OnlineAction::RestoreLrs
                );
                assert_eq!(observation.lrs_tuning.maintenance_interval, 50);
            }
        }
    }

    #[test]
    fn stalled_search_gets_age_bias_after_confirmation() {
        let mut controller = OnlineController::new(
            OnlineControlConfig::enabled(OnlineControlMode::Active),
            false,
            LrsTuning::default(),
            SelectionStrategy::SmallestFirst,
            u32::MAX,
            snapshot(0, 0, 0, 100),
        )
        .unwrap();

        let first = controller
            .observe(snapshot(100, 100, 0, 100), u32::MAX)
            .unwrap();
        assert!(first.event.is_none());
        let second = controller
            .observe(snapshot(200, 200, 0, 100), u32::MAX)
            .unwrap();
        assert_eq!(
            second.event.as_ref().unwrap().action,
            OnlineAction::BiasAgeSelection
        );
        assert_eq!(
            second.selection,
            SelectionStrategy::AgeWeight(4),
            "smallest-first must retain a reversible age fallback"
        );

        for window in 3..=5 {
            let restored = controller
                .observe(
                    snapshot(window * 100, window * 100, window - 2, 100),
                    u32::MAX,
                )
                .unwrap();
            if window == 5 {
                assert_eq!(
                    restored.event.as_ref().unwrap().action,
                    OnlineAction::RestoreSelection
                );
                assert_eq!(restored.selection, SelectionStrategy::SmallestFirst);
            }
        }
    }

    #[test]
    fn redirect_limit_is_enforced_without_disabling_observation() {
        let mut controller = OnlineController::new(
            OnlineControlConfig {
                mode: OnlineControlMode::Active,
                observation_interval: 100,
                max_redirects: 0,
            },
            true,
            LrsTuning::default(),
            SelectionStrategy::AgeWeight(5),
            u32::MAX,
            snapshot(0, 0, 0, 0),
        )
        .unwrap();
        let observation = controller
            .observe(snapshot(100, 100, 2_000, 10_000), u32::MAX)
            .unwrap();
        assert_eq!(observation.regime, OnlineRegime::Explosive);
        assert!(observation.event.is_none());
        assert_eq!(observation.lrs_tuning, LrsTuning::default());
    }

    #[test]
    fn observe_only_never_changes_runtime_controls() {
        let base = LrsTuning::default();
        let mut controller = OnlineController::new(
            OnlineControlConfig::enabled(OnlineControlMode::Observe),
            true,
            base,
            SelectionStrategy::AgeWeight(5),
            u32::MAX,
            snapshot(0, 0, 0, 0),
        )
        .unwrap();
        let observation = controller
            .observe(snapshot(100, 100, 2_000, 10_000), u32::MAX)
            .unwrap();
        assert_eq!(observation.regime, OnlineRegime::Explosive);
        assert!(observation.event.is_none());
        assert_eq!(observation.lrs_tuning, base);
        assert_eq!(observation.selection, SelectionStrategy::AgeWeight(5));
    }

    #[test]
    fn sos_stall_relaxes_only_the_online_restriction() {
        let mut controller = OnlineController::new(
            OnlineControlConfig::enabled(OnlineControlMode::Active),
            false,
            LrsTuning::default(),
            SelectionStrategy::AgeWeight(5),
            100,
            snapshot(0, 0, 0, 100),
        )
        .unwrap();
        let observation = controller.observe(snapshot(100, 100, 0, 0), 100).unwrap();
        assert_eq!(observation.regime, OnlineRegime::SosStalled);
        assert_eq!(
            observation.event.as_ref().unwrap().action,
            OnlineAction::RelaxSos
        );
        assert_eq!(observation.sos_depth, u32::MAX);
    }
}

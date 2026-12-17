//! Alertas com histerese: disparam ao passar de um valor e só se desfazem ao
//! voltar além de outro, para um valor oscilando na fronteira não virar spam.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::sensor::{Sample, SensorKind, Unit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Dispara quando o valor passa acima do gatilho.
    #[default]
    Above,
    /// Dispara quando o valor cai abaixo do gatilho.
    Below,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertRule {
    pub enabled: bool,
    /// `SensorKind::name()`. Vale para todas as instâncias do sensor (cada núcleo, cada volume).
    pub sensor: String,
    pub direction: Direction,
    /// Valor que dispara, na unidade do sensor.
    pub trigger: f32,
    /// Valor que desfaz o alerta. Para "acima", fica abaixo do gatilho.
    pub clear: f32,
    /// Quantas leituras seguidas além do gatilho antes de disparar.
    pub sustain: u32,
}

impl Default for AlertRule {
    fn default() -> AlertRule {
        AlertRule {
            enabled: true,
            sensor: String::new(),
            direction: Direction::Above,
            trigger: 0.0,
            clear: 0.0,
            sustain: 3,
        }
    }
}

impl AlertRule {
    /// O valor de desfazer está do lado certo do gatilho?
    pub fn hysteresis_ok(&self) -> bool {
        match self.direction {
            Direction::Above => self.clear <= self.trigger,
            Direction::Below => self.clear >= self.trigger,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlertEvent {
    /// `true` ao disparar, `false` ao se desfazer.
    pub raised: bool,
    /// Posição da regra na configuração.
    pub rule: usize,
    pub kind: SensorKind,
    pub instance: [u8; 16],
    pub unit: Unit,
    pub label: String,
    pub value: f32,
    pub direction: Direction,
    pub trigger: f32,
}

#[derive(Default)]
struct State {
    streak: u32,
    active: bool,
}

pub struct AlertEngine {
    rules: Vec<(usize, SensorKind, AlertRule)>,
    states: HashMap<(usize, [u8; 16]), State>,
}

impl AlertEngine {
    /// Regras desligadas, de sensor desconhecido ou com histerese invertida são ignoradas.
    pub fn new(rules: &[AlertRule]) -> AlertEngine {
        let rules = rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.enabled && r.hysteresis_ok())
            .filter_map(|(index, r)| Some((index, SensorKind::from_name(&r.sensor)?, r.clone())))
            .collect();
        AlertEngine { rules, states: HashMap::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Avalia uma leitura contra todas as regras do sensor.
    pub fn observe(&mut self, sample: &Sample, out: &mut Vec<AlertEvent>) {
        for (index, kind, rule) in &self.rules {
            if *kind != sample.kind {
                continue;
            }
            let state = self.states.entry((*index, sample.instance)).or_default();
            let (beyond_trigger, back_past_clear) = match rule.direction {
                Direction::Above => (sample.value > rule.trigger, sample.value < rule.clear),
                Direction::Below => (sample.value < rule.trigger, sample.value > rule.clear),
            };
            let raised = if state.active {
                if !back_past_clear {
                    continue;
                }
                *state = State::default();
                false
            } else {
                state.streak = if beyond_trigger { state.streak + 1 } else { 0 };
                if state.streak < rule.sustain.max(1) {
                    continue;
                }
                state.active = true;
                true
            };
            out.push(AlertEvent {
                raised,
                rule: *index,
                kind: *kind,
                instance: sample.instance,
                unit: sample.unit,
                label: sample.label.to_string(),
                value: sample.value,
                direction: rule.direction,
                trigger: rule.trigger,
            });
        }
    }

    /// Após uma lacuna, leituras de antes e depois não contam como seguidas.
    pub fn reset_streaks(&mut self) {
        for state in self.states.values_mut() {
            state.streak = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(direction: Direction, trigger: f32, clear: f32, sustain: u32) -> AlertRule {
        AlertRule { sensor: "cpu_total".into(), direction, trigger, clear, sustain, ..Default::default() }
    }

    fn feed(engine: &mut AlertEngine, values: &[f32]) -> Vec<(usize, bool)> {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for (step, &value) in values.iter().enumerate() {
            let sample = Sample {
                kind: SensorKind::CpuTotal,
                instance: [0; 16],
                unit: Unit::Percent,
                label: "CPU".into(),
                value,
            };
            engine.observe(&sample, &mut out);
            seen.extend(out.drain(..).map(|e| (step, e.raised)));
        }
        seen
    }

    #[test]
    fn raises_after_sustain_and_clears_past_hysteresis() {
        let mut engine = AlertEngine::new(&[rule(Direction::Above, 90.0, 80.0, 3)]);
        //                               0     1     2     3     4     5     6     7     8
        let seen = feed(&mut engine, &[91.0, 95.0, 92.0, 99.0, 85.0, 91.0, 80.0, 79.0, 91.0]);
        // Dispara na 3ª leitura seguida; 85 e 80 não desfazem (precisa cair abaixo de 80); 79 desfaz.
        assert_eq!(seen, [(2, true), (7, false)]);
    }

    #[test]
    fn interrupted_streak_starts_over() {
        let mut engine = AlertEngine::new(&[rule(Direction::Above, 90.0, 80.0, 3)]);
        assert_eq!(feed(&mut engine, &[91.0, 91.0, 50.0, 91.0, 91.0]), []);
        assert_eq!(feed(&mut engine, &[91.0]), [(0, true)]);
    }

    #[test]
    fn below_direction_mirrors() {
        let mut engine = AlertEngine::new(&[rule(Direction::Below, 10.0, 15.0, 1)]);
        assert_eq!(feed(&mut engine, &[12.0, 9.0, 14.0, 15.0, 16.0, 9.5]), [(1, true), (4, false), (5, true)]);
    }

    #[test]
    fn instances_are_tracked_apart() {
        let mut engine = AlertEngine::new(&[rule(Direction::Above, 90.0, 80.0, 1)]);
        let mut out = Vec::new();
        for (core, value) in [(0u8, 95.0), (1, 50.0), (0, 96.0), (1, 97.0)] {
            let mut instance = [0u8; 16];
            instance[0] = core;
            let sample =
                Sample { kind: SensorKind::CpuTotal, instance, unit: Unit::Percent, label: "c".into(), value };
            engine.observe(&sample, &mut out);
        }
        let raised: Vec<u8> = out.iter().map(|e| e.instance[0]).collect();
        assert_eq!(raised, [0, 1]);
    }

    #[test]
    fn invalid_rules_are_ignored() {
        let rules = [
            AlertRule { enabled: false, ..rule(Direction::Above, 1.0, 0.0, 1) },
            AlertRule { sensor: "nope".into(), ..rule(Direction::Above, 1.0, 0.0, 1) },
            // Histerese invertida: desfazer acima do gatilho num alerta "acima".
            rule(Direction::Above, 90.0, 95.0, 1),
        ];
        assert!(AlertEngine::new(&rules).is_empty());
        assert!(rule(Direction::Above, 90.0, 90.0, 1).hysteresis_ok());
    }

    #[test]
    fn gap_breaks_the_streak_but_keeps_active_alerts() {
        let mut engine = AlertEngine::new(&[rule(Direction::Above, 90.0, 80.0, 2)]);
        assert_eq!(feed(&mut engine, &[91.0]), []);
        engine.reset_streaks();
        assert_eq!(feed(&mut engine, &[91.0, 91.0]), [(1, true)]);
        engine.reset_streaks();
        assert_eq!(feed(&mut engine, &[70.0]), [(0, false)]);
    }
}

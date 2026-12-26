//! The pictures of a panel: a ring that is cut by its values, and bars beside each other. What they
//! say in words stands here too, because a picture alone tells nothing to a screen reader.
use crate::parts::Colour;

/// The least share of the ring that something has which is there at all: it can be seen.
const LEAST: f64 = 0.04;

/// One value of a picture, and what it is of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measure {
    /// Never below zero.
    pub value: f64,
    pub label: String,
    pub colour: Option<Colour>,
}

impl Measure {
    /// `Failed: 2`
    pub fn words(&self) -> String {
        let text = format!("{:.2}", self.value);
        let number = text.trim_end_matches('0').trim_end_matches('.');
        if self.label.is_empty() { number.to_owned() } else { format!("{}: {number}", self.label) }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ring {
    pub parts: Vec<Measure>,
    pub size: f32,
    /// In its middle.
    pub text: String,
}

impl Ring {
    pub const MOST: usize = 12;

    pub fn words(&self) -> Vec<String> {
        let text = Some(self.text.clone()).filter(|text| !text.is_empty());
        text.into_iter().chain(self.parts.iter().map(Measure::words)).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bars {
    pub bars: Vec<Measure>,
    pub height: f32,
}

impl Bars {
    pub const MOST: usize = 60;

    pub fn words(&self) -> Vec<String> {
        self.bars.iter().map(Measure::words).collect()
    }

    /// How high each one is, from 0 to 1: the largest is whole.
    pub fn heights(&self) -> Vec<f32> {
        let most = self.bars.iter().map(|bar| bar.value).fold(0., f64::max);
        self.bars.iter().map(|bar| if most > 0. { (bar.value / most) as f32 } else { 0. }).collect()
    }
}

/// Where each value begins and ends on a ring, from 0 to 1 the way a clock goes. What is there but
/// small gets [`LEAST`], and the others share the rest.
pub fn around(values: &[f64]) -> Vec<(f32, f32)> {
    let mut raised = vec![false; values.len()];
    let share = |raised: &[bool], i: usize| {
        if raised[i] {
            return LEAST;
        }
        let rest: f64 = values.iter().zip(raised).filter(|(_, raised)| !**raised).map(|(value, _)| value).sum();
        let room = 1. - LEAST * raised.iter().filter(|raised| **raised).count() as f64;
        if rest > 0. { values[i] / rest * room } else { 0. }
    };
    // Raising one makes the others smaller, so each time only one.
    while let Some(small) = (0..values.len()).find(|i| values[*i] > 0. && !raised[*i] && share(&raised, *i) < LEAST) {
        raised[small] = true;
    }
    let mut at = 0.;
    let mut one = |i| {
        let from = at;
        at += share(&raised, i);
        (from as f32, at as f32)
    };
    (0..values.len()).map(&mut one).collect()
}

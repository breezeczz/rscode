// LanguageFeatureDebounceService's built-product settings for the folding range registry.
use std::{collections::VecDeque, time::Duration};

#[derive(Default)]
struct Samples {
    recent: VecDeque<f64>,
    sum: f64,
}
impl Samples {
    fn update(&mut self, ms: f64) {
        if self.recent.len() == 6 {
            self.sum -= self.recent.pop_front().unwrap();
        }
        self.recent.push_back(ms);
        self.sum += ms;
    }
    fn average(&self) -> f64 {
        self.sum / self.recent.len() as f64
    }
}

/// At most 50 model/provider combinations. Crossing the limit keeps the newest 35.
#[derive(Default)]
pub struct FoldingDebounce {
    cache: VecDeque<((u64, bool), Samples)>,
}
impl FoldingDebounce {
    fn recent(&mut self, key: (u64, bool)) -> Option<&mut Samples> {
        let i = self.cache.iter().position(|(k, _)| *k == key)?;
        let v = self.cache.remove(i).unwrap();
        self.cache.push_back(v);
        Some(&mut self.cache.back_mut().unwrap().1)
    }
    pub fn delay(&mut self, model: u64, has_syntax: bool) -> Duration {
        let ms = if let Some(samples) = self.recent((model, has_syntax)) {
            samples.average()
        } else {
            // MovingAverage.update, followed by JS integer truncation and the initial 300 ms fallback.
            let mut overall = 0.;
            for (index, (_, s)) in self.cache.iter().enumerate() {
                overall += (s.average() - overall) / (index + 1) as f64;
            }
            let ms = overall.trunc();
            if ms == 0. {
                300.
            } else {
                ms
            }
        };
        Duration::from_secs_f64(ms.clamp(200., 40000.) / 1000.)
    }
    pub fn update(&mut self, model: u64, has_syntax: bool, elapsed: Duration) {
        let key = (model, has_syntax);
        let ms = elapsed.as_secs_f64() * 1000.;
        if let Some(samples) = self.recent(key) {
            samples.update(ms);
            return;
        }
        let mut samples = Samples::default();
        samples.update(ms);
        self.cache.push_back((key, samples));
        if self.cache.len() > 50 {
            self.cache.drain(..self.cache.len() - 35);
        }
    }
}

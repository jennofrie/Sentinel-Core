//! Findings, verdicts and the composite score.
//!
//! Every source turns its answer into zero or more [`Finding`]s. The scorer is
//! a pure function over findings, so it can be tested without the network.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// What a single finding says about the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Context only (geolocation, open ports, registration date): no opinion.
    Info,
    /// Evidence the target is legitimate (allowlists, known-good files).
    Benign,
    Suspicious,
    Malicious,
}

/// The overall verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    /// No source had an opinion (no keys, not found anywhere, non-routable).
    Unknown,
    Benign,
    Suspicious,
    Malicious,
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Verdict::Unknown => "UNKNOWN",
            Verdict::Benign => "BENIGN",
            Verdict::Suspicious => "SUSPICIOUS",
            Verdict::Malicious => "MALICIOUS",
        })
    }
}

/// One piece of evidence from one source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub source: String,
    pub level: Level,
    /// 0-100: how bad (for Malicious/Suspicious) or how strongly good (Benign).
    pub score: u8,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Finding {
    pub fn new(source: &str, level: Level, score: u8, reason: impl Into<String>) -> Self {
        Self {
            source: source.to_string(),
            level,
            score: score.min(100),
            reason: reason.into(),
            tags: vec![],
        }
    }
    pub fn info(source: &str, reason: impl Into<String>) -> Self {
        Self::new(source, Level::Info, 0, reason)
    }
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }
    /// Whether this finding expresses an opinion (counts towards coverage).
    pub fn has_opinion(&self) -> bool {
        self.level != Level::Info
    }
}

/// Scoring settings, configurable in `[scoring]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Scoring {
    /// Score at or above which the verdict is Malicious.
    pub malicious: u8,
    /// Score at or above which the verdict is Suspicious.
    pub suspicious: u8,
    /// Per-source multipliers (0.0-2.0). Unlisted sources weigh 1.0.
    pub weights: BTreeMap<String, f64>,
}

impl Default for Scoring {
    fn default() -> Self {
        Self {
            malicious: 70,
            suspicious: 40,
            weights: BTreeMap::new(),
        }
    }
}

/// A finding's contribution, for `--explain`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    pub source: String,
    pub level: Level,
    pub raw: u8,
    pub weight: f64,
    pub effective: f64,
    pub reason: String,
}

/// The scorer's output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assessment {
    pub verdict: Verdict,
    pub risk_score: u32,
    pub contributions: Vec<Contribution>,
    pub summary: String,
}

impl Scoring {
    fn weight(&self, source: &str) -> f64 {
        self.weights
            .get(source)
            .copied()
            .unwrap_or(1.0)
            .clamp(0.0, 2.0)
    }

    /// Combine findings into a verdict.
    ///
    /// - The risk score is the strongest weighted bad signal, raised slightly
    ///   when several independent sources agree (corroboration), then lowered
    ///   by the strongest benign signal.
    /// - With no opinions at all the verdict is Unknown, never Benign.
    pub fn assess(&self, findings: &[Finding]) -> Assessment {
        let mut contributions = Vec::new();
        let mut bad: Vec<f64> = Vec::new();
        let mut bad_sources = std::collections::BTreeSet::new();
        let mut benign_max: f64 = 0.0;
        let mut opinions = 0;

        for f in findings {
            let w = self.weight(&f.source);
            let eff = (f.score as f64 * w).min(100.0);
            if f.has_opinion() {
                opinions += 1;
            }
            match f.level {
                Level::Malicious | Level::Suspicious => {
                    bad.push(eff);
                    if eff >= self.suspicious as f64 {
                        bad_sources.insert(f.source.clone());
                    }
                }
                Level::Benign => benign_max = benign_max.max(eff),
                Level::Info => {}
            }
            contributions.push(Contribution {
                source: f.source.clone(),
                level: f.level,
                raw: f.score,
                weight: w,
                effective: (eff * 10.0).round() / 10.0,
                reason: f.reason.clone(),
            });
        }

        let strongest = bad.iter().cloned().fold(0.0_f64, f64::max);
        // +5 per additional independent source that is at least suspicious, max +15.
        let corroboration = (bad_sources.len().saturating_sub(1) as f64 * 5.0).min(15.0);
        let mut score = if strongest > 0.0 {
            (strongest + corroboration).min(100.0)
        } else {
            0.0
        };
        // Strong benign evidence (known-good file, business allowlist) pulls the score down.
        score = (score - benign_max * 0.5).max(0.0);
        let risk = score.round() as u32;

        let verdict = if opinions == 0 {
            Verdict::Unknown
        } else if risk >= self.malicious as u32 {
            Verdict::Malicious
        } else if risk >= self.suspicious as u32 {
            Verdict::Suspicious
        } else {
            Verdict::Benign
        };

        contributions.sort_by(|a, b| {
            b.effective
                .partial_cmp(&a.effective)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let top_bad = contributions
            .iter()
            .find(|c| matches!(c.level, Level::Malicious | Level::Suspicious));
        let top_good = contributions.iter().find(|c| c.level == Level::Benign);
        let summary = match verdict {
            Verdict::Unknown => "no source had an opinion on this indicator".to_string(),
            Verdict::Benign => top_good
                .map(|c| format!("{}: {}", c.source, c.reason))
                .unwrap_or_else(|| "sources found nothing malicious".to_string()),
            _ => top_bad
                .or(top_good)
                .map(|c| format!("{}: {}", c.source, c.reason))
                .unwrap_or_default(),
        };
        Assessment {
            verdict,
            risk_score: risk,
            contributions,
            summary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(src: &str, level: Level, score: u8) -> Finding {
        Finding::new(src, level, score, "r")
    }

    #[test]
    fn no_opinion_is_unknown_not_safe() {
        let a = Scoring::default().assess(&[Finding::info("shodan", "ports 80, 443")]);
        assert_eq!(a.verdict, Verdict::Unknown);
        assert_eq!(a.risk_score, 0);
        assert_eq!(Scoring::default().assess(&[]).verdict, Verdict::Unknown);
    }

    #[test]
    fn clean_answers_are_benign() {
        let a = Scoring::default().assess(&[
            f("virustotal", Level::Benign, 0),
            f("abuseipdb", Level::Benign, 0),
        ]);
        assert_eq!(a.verdict, Verdict::Benign);
    }

    #[test]
    fn strongest_signal_wins_and_corroboration_adds() {
        let one = Scoring::default().assess(&[f("abuseipdb", Level::Malicious, 80)]);
        assert_eq!((one.verdict, one.risk_score), (Verdict::Malicious, 80));
        let three = Scoring::default().assess(&[
            f("abuseipdb", Level::Malicious, 80),
            f("otx", Level::Suspicious, 60),
            f("feeds", Level::Malicious, 90),
        ]);
        assert_eq!(three.risk_score, 100); // 90 + 2 corroborating sources * 5
        let weak = Scoring::default().assess(&[
            f("otx", Level::Suspicious, 45),
            f("virustotal", Level::Benign, 0),
        ]);
        assert_eq!(weak.verdict, Verdict::Suspicious);
    }

    #[test]
    fn benign_evidence_lowers_score() {
        let a = Scoring::default().assess(&[
            f("virustotal", Level::Suspicious, 45),
            f("hashlookup", Level::Benign, 90),
        ]);
        assert_eq!(a.risk_score, 0);
        assert_eq!(a.verdict, Verdict::Benign);
    }

    #[test]
    fn weights_apply() {
        let mut s = Scoring::default();
        s.weights.insert("otx".into(), 0.5);
        let a = s.assess(&[f("otx", Level::Malicious, 80)]);
        assert_eq!((a.verdict, a.risk_score), (Verdict::Suspicious, 40));
        s.weights.insert("otx".into(), 9.0); // clamped to 2.0, score capped at 100
        assert_eq!(s.assess(&[f("otx", Level::Malicious, 80)]).risk_score, 100);
    }

    #[test]
    fn benign_summary_cites_benign_evidence() {
        let a = Scoring::default().assess(&[
            Finding::new("otx", Level::Suspicious, 40, "in 3 pulses"),
            Finding::new("hashlookup", Level::Benign, 90, "known-good file"),
        ]);
        assert_eq!(a.verdict, Verdict::Benign);
        assert!(a.summary.contains("known-good"), "{}", a.summary);
    }

    #[test]
    fn summary_names_top_contributor() {
        let a = Scoring::default().assess(&[
            Finding::new("feeds", Level::Malicious, 90, "listed on Spamhaus DROP"),
            f("otx", Level::Suspicious, 40),
        ]);
        assert!(a.summary.contains("Spamhaus DROP"), "{}", a.summary);
        assert_eq!(a.contributions[0].source, "feeds");
    }
}

//! What the king is up to while a test runs, and what he says about the result.
//! Jokes only: the verdict and the numbers always stand next to them in plain words.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use balance_mcp_core::Verdict;

use crate::soft;
use crate::text::Language;

/// Seconds that a line stays. A short trip shows one line of each chapter.
const LINE: f64 = 1.1;

/// The jokes of one language.
struct Quips {
    /// A trip goes through these in order, then starts again after the first.
    chapters: [&'static [&'static str]; 5],
    pass: &'static [&'static str],
    fail: &'static [&'static str],
    unclear: &'static [&'static str],
}

static ENGLISH: Quips = Quips {
    chapters: [
        &[
            "Sharpening the sword…",
            "Polishing the crown…",
            "Packing potions…",
            "Saving the game, just in case…",
            "Looking for the other boot…",
        ],
        &[
            "Slaying monsters…",
            "Chasing a goblin…",
            "Bonking slimes…",
            "Explaining parries to a skeleton…",
            "Being chased by a chicken…",
        ],
        &[
            "Collecting gold…",
            "Smashing pots for coins…",
            "Opening a chest that may be a mimic…",
            "Haggling with the merchant…",
            "Picking up everything that isn't nailed down…",
        ],
        &[
            "Levelling up…",
            "Regretting the skill points…",
            "Reading a tooltip twice…",
            "Equipping a hat for +1 charm…",
            "Skipping the tutorial…",
        ],
        &[
            "Knocking on the boss's door…",
            "Dodging the second phase…",
            "Rolling through the fire…",
            "Drinking the last potion…",
            "Blaming the lag…",
        ],
    ],
    pass: &[
        "The king approves. The sword is back in its sheath.",
        "Even the boss admits that it was fair.",
        "The bards are already working on the song.",
        "Victory! The loot goes to whoever tuned this.",
    ],
    fail: &[
        "The king has seen things. Fix the numbers.",
        "The goblins send their thanks for this version.",
        "You died. The numbers will respawn.",
        "The blacksmith says it wasn't the sword's fault.",
    ],
    unclear: &[
        "The dice are still rolling.",
        "The oracle shrugged.",
        "The king wants a rematch.",
    ],
};

static TURKISH: Quips = Quips {
    chapters: [
        &[
            "Kılıç bileniyor…",
            "Taç parlatılıyor…",
            "İksirler çantaya diziliyor…",
            "Ne olur ne olmaz, oyun kaydediliyor…",
            "Çizmenin teki aranıyor…",
        ],
        &[
            "Yaratıklar kesiliyor…",
            "Goblin kovalanıyor…",
            "Slime'lar pataklanıyor…",
            "İskelete parry anlatılıyor…",
            "Tavuktan kaçılıyor…",
        ],
        &[
            "Altın toplanıyor…",
            "Altın için küpler kırılıyor…",
            "Sandık açılıyor, umarım mimic değildir…",
            "Tüccarla pazarlık ediliyor…",
            "Yerde ne varsa çantaya atılıyor…",
        ],
        &[
            "Seviye atlanıyor…",
            "Yetenek puanlarına pişman olunuyor…",
            "Eşya açıklaması ikinci kez okunuyor…",
            "+1 karizma için şapka takılıyor…",
            "Eğitim bölümü atlanıyor…",
        ],
        &[
            "Boss'un kapısı çalınıyor…",
            "Boss'un ikinci fazından kaçılıyor…",
            "Ateşin içinden yuvarlanılıyor…",
            "Son iksir içiliyor…",
            "Suç lag'a atılıyor…",
        ],
    ],
    pass: &[
        "Kral onayladı, kılıç kınına girdi.",
        "Boss bile adil olduğunu kabul etti.",
        "Ozanlar destanı yazmaya başladı.",
        "Zafer! Ganimet bu ayarı yapana gidiyor.",
    ],
    fail: &[
        "Kral neler gördü neler. Sayılara bir el at.",
        "Goblinler bu sürüm için teşekkür ediyor.",
        "Öldün. Sayılar birazdan yeniden doğacak.",
        "Demirci, suçun kılıçta olmadığını söylüyor.",
    ],
    unclear: &[
        "Zarlar hâlâ yuvarlanıyor.",
        "Kâhin omuz silkti.",
        "Kral rövanş istiyor.",
    ],
};

fn quips(language: Language) -> &'static Quips {
    match language {
        Language::English => &ENGLISH,
        Language::Turkish => &TURKISH,
    }
}

/// One journey of the king. Its jokes stay the same until the next one.
#[derive(Debug, Clone, Copy)]
pub struct Trip {
    seed: u64,
    since: f64,
}

impl Trip {
    /// `now` is in seconds from any fixed moment.
    pub fn start(now: f64) -> Self {
        // Only the jokes depend on the clock, never a result.
        let clock = SystemTime::now().duration_since(UNIX_EPOCH);
        let seed = clock.map_or(0, |time| time.as_nanos() as u64);
        Self { seed, since: now }
    }

    /// What goes on at a moment, and how long until the next line.
    pub fn news(&self, language: Language, now: f64) -> (&'static str, Duration) {
        let age = (now - self.since).max(0.0);
        let line = (age / LINE).floor();
        let left = Duration::from_secs_f64((line + 1.0) * LINE - age);
        let line = line as usize;
        let chapters = &quips(language).chapters;
        let chapter = match line {
            0 => 0,
            _ => 1 + (line - 1) % (chapters.len() - 1),
        };
        // Every round moves on within the chapter, so nothing repeats soon.
        let round = line.saturating_sub(1) / (chapters.len() - 1);
        (self.pick(chapters[chapter], chapter, round), left)
    }

    /// The king's word on the result.
    pub fn comment(&self, language: Language, verdict: Verdict) -> &'static str {
        let quips = quips(language);
        let lines = match verdict {
            Verdict::Pass => quips.pass,
            Verdict::Fail => quips.fail,
            Verdict::Inconclusive => quips.unclear,
        };
        self.pick(lines, 0, 0)
    }

    fn pick(&self, lines: &[&'static str], salt: usize, step: usize) -> &'static str {
        let start = soft::scramble(self.seed.wrapping_add(salt as u64)) % lines.len() as u64;
        lines[(start as usize + step) % lines.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trip_tells_the_chapters_in_order_and_repeats_nothing_soon() {
        for language in Language::ALL {
            let chapters = &quips(language).chapters;
            for seed in 0..50 {
                let trip = Trip { seed, since: 7.0 };
                let line = |n: usize| trip.news(language, 7.0 + (n as f64 + 0.5) * LINE).0;
                for (n, chapter) in chapters.iter().enumerate() {
                    assert!(chapter.contains(&line(n)));
                }
                // The way starts again, but nobody sharpens the sword twice.
                assert!(chapters[1].contains(&line(5)));
                let mut seen: Vec<_> = (0..21).map(line).collect();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), 21);
            }
        }
    }

    #[test]
    fn a_line_stays_until_the_next_one_is_due() {
        let trip = Trip {
            seed: 3,
            since: 0.0,
        };
        let (first, left) = trip.news(Language::English, 0.2);
        assert!((left.as_secs_f64() - (LINE - 0.2)).abs() < 1e-6);
        assert_eq!(trip.news(Language::English, LINE - 0.01).0, first);
        assert_ne!(trip.news(Language::English, LINE + 0.01).0, first);
    }

    #[test]
    fn trips_differ_and_both_languages_have_as_many_jokes() {
        let first = |seed| Trip { seed, since: 0.0 }.news(Language::Turkish, 0.0).0;
        assert!((1..20).any(|seed| first(seed) != first(0)));
        let count = |q: &Quips| {
            let chapters = q.chapters.map(<[_]>::len);
            (chapters, q.pass.len(), q.fail.len(), q.unclear.len())
        };
        assert_eq!(count(&ENGLISH), count(&TURKISH));
    }
}

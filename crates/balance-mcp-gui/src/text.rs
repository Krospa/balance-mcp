//! Every word the window shows, in each language.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Turkish];

    /// The language of the operating system, or English.
    pub fn of_system() -> Self {
        match sys_locale::get_locale() {
            Some(locale) if locale.to_lowercase().starts_with("tr") => Self::Turkish,
            _ => Self::English,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Turkish => "Türkçe",
        }
    }

    pub fn text(self) -> &'static Text {
        match self {
            Self::English => &ENGLISH,
            Self::Turkish => &TURKISH,
        }
    }
}

macro_rules! texts {
    ($($key:ident: $english:literal, $turkish:literal;)*) => {
        /// The words of one language. A missing translation does not compile.
        #[derive(Debug)]
        pub struct Text { language: Language, $(pub $key: &'static str,)* }
        static ENGLISH: Text = Text { language: Language::English, $($key: $english,)* };
        static TURKISH: Text = Text { language: Language::Turkish, $($key: $turkish,)* };
    };
}

texts! {
    file: "File", "Dosya";
    edit: "Edit", "Düzenle";
    view: "View", "Görünüm";
    new_model: "New model…", "Yeni model…";
    edit_model: "Model contents…", "Model içeriği…";
    open: "Open…", "Aç…";
    samples: "Samples", "Örnekler";
    save: "Save", "Kaydet";
    save_as: "Save as…", "Farklı kaydet…";
    unsaved: "not saved", "kaydedilmedi";
    undo_all: "Undo all", "Tümünü geri al";
    undo_one: "Back to the saved value", "Kayıtlı değere dön";
    model_files: "Model files", "Model dosyaları";
    animation: "Animations", "Animasyonlar";
    missed_these: "Missed:", "Tutmayan:";
    runs_in: "runs in", "oyun,";
    runs: "Runs", "Oyun sayısı";
    seed: "Seed", "Seed";
    seed_hint: "The same seed always gives the same result. Try another one to see whether a result was luck.", "Aynı seed her zaman aynı sonucu verir. Bir sonucun şans eseri olup olmadığını görmek için başka bir sayı dene.";
    bot: "Bot", "Bot";
    bot_hint: "How the simulated player picks and buys", "Simülasyondaki oyuncunun seçme ve satın alma biçimi";
    run: "Run the test", "Testi çalıştır";
    numbers: "Numbers", "Sayılar";
    numbers_hint: "Drag a number to try it. The file changes only when you save.", "Denemek için bir sayıyı sürükle. Dosya yalnızca kaydettiğinde değişir.";
    no_numbers: "This model has no tunable numbers.", "Bu modelde ayarlanabilir sayı yok.";
    general: "General", "Genel";
    items: "Items", "Eşyalar";
    weight: "how often offered", "gelme sıklığı";
    price: "price", "fiyat";
    tier: "tier", "kademe";
    profile_uses: "This player always uses", "Bu oyuncu hep şunu kullanır:";
    from: "from", "başlangıç";
    locked: "Locked in the model file", "Model dosyasında kilitli";
    all_met: "Every target is met", "Bütün hedefler tutuyor";
    not_met: "Not balanced yet", "Henüz dengeli değil";
    unclear: "Too close to call", "Sonuç henüz belirsiz";
    no_targets: "No targets in this model", "Bu modelde hedef yok";
    testing: "Out testing…", "Teste gitti…";
    drop_here: "Drop the model here", "Modeli buraya bırak";
    drop_short: "Drop a .json", ".json bırak";
    open_hint: "Drop a model here, or click to open one", "Modeli buraya bırak ya da tıklayıp seç";
    drop_hint: "It opens at once and the king tests it.", "Hemen açılır ve kral teste gider.";
    only_json: "Only .json models can be opened", "Yalnızca .json modelleri açılabilir";
    try_more_runs: "More runs would settle it.", "Daha fazla oyun sonucu netleştirir.";
    tab_results: "Results", "Sonuçlar";
    tab_items: "Item worth", "Eşya değeri";
    tab_policies: "Strategies", "Stratejiler";
    tab_sensitivity: "What matters", "Neyin etkisi büyük";
    tab_suggest: "Suggest a fix", "Düzeltme öner";
    tab_run: "One run", "Tek oyun";
    targets: "Targets", "Hedefler";
    pass: "met", "tutuyor";
    fail: "missed", "tutmuyor";
    inconclusive: "unclear", "belirsiz";
    wanted: "wanted", "istenen";
    was: "was", "önce";
    at_least: "at least", "en az";
    at_most: "at most", "en çok";
    decided_by: "decided by", "belirleyen:";
    no_value: "cannot be computed", "hesaplanamıyor";
    outcomes: "How runs end", "Oyunlar nasıl bitiyor";
    still_running: "Runs still going", "Süren oyunların payı";
    spread: "Spread", "Dağılım";
    mean: "mean", "ortalama";
    typical: "typical", "tipik";
    worst_tenth: "lowest 10%", "en düşük %10";
    best_tenth: "highest 10%", "en yüksek %10";
    gained: "more than in the saved version", "kayıtlı sürümden fazla";
    lost: "less than in the saved version", "kayıtlı sürümden az";
    analyse: "Work it out", "Hesapla";
    working: "Working…", "Hesaplanıyor…";
    outdated: "The numbers have changed since this was worked out.", "Bu hesaptan sonra sayılar değişti.";
    items_hint: "Replays the same runs without each item. Below zero, the item lowers the result compared with what the bot takes instead.", "Aynı oyunları her eşya olmadan yeniden oynatır. Sıfırın altındaki eşya, botun onun yerine alacağına göre sonucu düşürüyor demektir.";
    measured_on: "Measured on", "Ölçülen";
    taken: "Taken in", "Alınma";
    policies_hint: "If one strategy wins far more often than the others, players will find it too.", "Bir strateji diğerlerinden çok daha fazla kazanıyorsa oyuncular da onu bulur.";
    average: "average", "ortalama";
    maxed_at: "maxed at", "dolduğu an";
    never: "never", "hiç";
    maxed_hint: "Maxed at: average over the runs that got there, and the share that never did.", "Dolduğu an: oraya ulaşan oyunların ortalaması ve hiç ulaşamayanların payı.";
    profile_params: "Own params", "Kendi sayıları";
    fixed_by_profile: "Fixed by the chosen player, so not tried:", "Seçili oyuncu tipi sabitlediği için denenmeyenler:";
    sensitivity_hint: "Nudges each number a little and shows how far the target moves.", "Her sayıyı biraz oynatır ve hedefin ne kadar değiştiğini gösterir.";
    target: "Target", "Hedef";
    automatic: "automatic", "otomatik";
    first_missed: "first one missed", "tutmayan ilk hedef";
    suggest_hint: "Searches for the smallest change that meets every target, then checks it with other random numbers. This can take a while.", "Bütün hedefleri tutturan en küçük değişikliği arar, sonra farklı rastgele sayılarla doğrular. Biraz sürebilir.";
    try_it: "Try these numbers", "Bu sayıları dene";
    already_met: "Every target is already met.", "Bütün hedefler zaten tutuyor.";
    no_fix: "No change of one or two numbers meets every target. This one comes closest:", "Bir veya iki sayıyı değiştirmek bütün hedefleri tutturmuyor. En çok yaklaşan:";
    no_fix_at_all: "No change of one or two numbers helps. Widen the limits of some numbers, or reconsider a target.", "Bir veya iki sayıyı değiştirmek işe yaramıyor. Bazı sayıların sınırlarını genişlet ya da bir hedefi yeniden düşün.";
    search_cut: "Time ran out before everything was tried.", "Her şey denenmeden süre doldu.";
    run_hint: "Replays one run step by step. The number picks which.", "Tek bir oyunu adım adım gösterir. Numara hangisi olduğunu seçer.";
    run_number: "Run", "Oyun";
    show: "Show", "Göster";
    lowest: "Lowest", "En düşük";
    highest: "Highest", "En yüksek";
    ended: "Ended", "Bitiş";
    choices: "What happened", "Neler oldu";
    took: "took", "aldı:";
    bought: "bought", "satın aldı:";
    instead_of: "over", "yerine:";
    stage: "stage", "aşama";
    lines: "Lines", "Çizgiler";
    new_title: "New model", "Yeni model";
    edit_title: "Edit model", "Modeli düzenle";
    template: "Start from", "Başlangıç şablonu";
    survivor: "Wave survival", "Dalgalara karşı hayatta kalma";
    gacha: "Gacha drop", "Gacha";
    duel: "Turn-based duel", "Sıra tabanlı düello";
    idle: "Idle economy", "Idle ekonomi";
    roguelite: "Roguelite upgrades", "Roguelite geliştirmeleri";
    survivor_about: "Enemy waves, upgrades to pick, a time to survive", "Düşman dalgaları, seçilen geliştirmeler, dayanılacak süre";
    gacha_about: "A chance per pull that grows until it is certain", "Her çekişte artan ve sonunda kesinleşen bir şans";
    duel_about: "Two fighters, hits and critical hits", "İki dövüşçü, vuruşlar ve kritik vuruşlar";
    idle_about: "Income, rising prices, a first prestige", "Gelir, artan fiyatlar, ilk prestij";
    roguelite_about: "A shop between runs and five kinds of players", "Koşular arası mağaza ve beş oyuncu tipi";
    cancel: "Cancel", "Vazgeç";
    apply: "Apply", "Uygula";
    basics: "Basics", "Temel";
    name: "Name", "Ad";
    description: "Description", "Açıklama";
    longest: "Longest run, in steps", "En uzun oyun (adım)";
    unit: "Time unit", "Zaman birimi";
    params_hint: "What each number does is set by the rules in the file, so numbers can be changed here but not added.", "Her sayının ne yaptığını dosyadaki kurallar belirler. Bu yüzden burada sayılar değiştirilebilir ama eklenemez.";
    adjustable: "Adjustable", "Ayarlanabilir";
    adjustable_hint: "Shows a slider, and lets the search and AI agents change it within the limits", "Kaydırıcı gösterir; düzeltme araması ve yapay zekâ ajanları sınırlar içinde değiştirebilir";
    lowest_allowed: "Min", "En az";
    highest_allowed: "Max", "En çok";
    waves: "Stages over time", "Zamana göre aşamalar";
    add_stage: "Add stage", "Aşama ekle";
    add_item: "Add item", "Eşya ekle";
    duplicate: "Duplicate", "Çoğalt";
    remove: "Remove", "Sil";
    max_stacks: "Most copies", "En çok kopya";
    changes_stat: "Changes", "Değiştirdiği";
    add_effect: "Add effect", "Etki ekle";
    flat: "adds", "ekler";
    percent: "adds a share", "oran ekler";
    multiply: "multiplies by", "çarpar";
    no_items: "This template has no items.", "Bu şablonda eşya yok.";
    add_target: "Add target", "Hedef ekle";
    share_of: "Share of runs that end in", "Şöyle biten oyunların payı:";
    metric_stat: "Metric", "Ölçüm";
    impact_on: "Effect of every item on", "Her eşyanın etkilediği:";
    problems: "To fix first", "Önce düzeltilecekler";
    try_unsaved: "Try it", "Dene";
    shop_is_closed: "No rule opens the shop in this model, so nobody can buy anything. Add { \"op\": \"shop\" } to the actions of a rule.", "Bu modelde mağazayı hiçbir kural açmıyor, bu yüzden kimse bir şey satın alamaz. Bir kuralın eylemlerine { \"op\": \"shop\" } ekle.";
    file_changed: "The file was changed by another program and has been read again.", "Dosya başka bir program tarafından değiştirildi ve yeniden okundu.";
    file_broken: "The file was changed but cannot be read:", "Dosya değişti ama okunamıyor:";
    saved_backup: "Saved. The old version is kept as", "Kaydedildi. Eski sürümün adı:";
    saved_new: "Saved.", "Kaydedildi.";
    leave_title: "Discard your changes?", "Değişikliklerin silinsin mi?";
    leave_body: "The numbers you tried have not been saved.", "Denediğin sayılar kaydedilmedi.";
    discard: "Discard", "Sil ve devam et";
}

impl Text {
    /// A number with up to four significant digits, written as the language does.
    pub fn number(&self, value: f64) -> String {
        if value == 0.0 {
            return "0".into();
        }
        let size = value.abs();
        if !(1e-4..1e12).contains(&size) {
            return self.point(&format!("{value:.2e}"));
        }
        let decimals = (3 - size.log10().floor() as i32).clamp(0, 7) as usize;
        let text = format!("{size:.decimals$}");
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        let part = part.trim_end_matches('0');
        let separator = match self.language {
            Language::English => ',',
            Language::Turkish => '.',
        };
        let mut out = String::new();
        for (i, digit) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                out.push(separator);
            }
            out.push(digit);
        }
        if !part.is_empty() {
            out = format!("{out}{}{part}", self.decimal());
        }
        if value < 0.0 {
            format!("−{out}")
        } else {
            out
        }
    }

    /// A share from 0 to 1 as a percentage.
    pub fn percentage(&self, share: f64) -> String {
        let text = format!("{:.1}", share * 100.0);
        let text = self.point(text.strip_suffix(".0").unwrap_or(&text));
        match self.language {
            Language::English => format!("{text}%"),
            Language::Turkish => format!("%{text}"),
        }
    }

    /// A number for an input field: exact, without grouping.
    pub fn input(&self, value: f64) -> String {
        // Hides rounding noise such as 0.30000000000000004.
        let rounded: f64 = format!("{value:.9e}").parse().unwrap_or(value);
        self.point(&rounded.to_string())
    }

    /// Reads what [`input`](Self::input) writes; a point works in any language.
    pub fn parse(&self, text: &str) -> Option<f64> {
        text.trim()
            .replace(',', ".")
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
    }

    fn decimal(&self) -> char {
        match self.language {
            Language::English => '.',
            Language::Turkish => ',',
        }
    }

    fn point(&self, text: &str) -> String {
        text.replace('.', &self.decimal().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        let (en, tr) = (Language::English.text(), Language::Turkish.text());
        assert_eq!(
            (en.number(0.021), tr.number(0.021)),
            ("0.021".into(), "0,021".into())
        );
        assert_eq!(
            (en.number(1234567.0), tr.number(1234567.0)),
            ("1,234,567".into(), "1.234.567".into())
        );
        assert_eq!(
            (en.number(-2.70341), en.number(0.0)),
            ("−2.703".into(), "0".into())
        );
        assert_eq!(en.number(9999.96), "10,000");
        assert_eq!(
            (en.percentage(0.2426), tr.percentage(0.2426)),
            ("24.3%".into(), "%24,3".into())
        );
        assert_eq!(tr.input(0.1 + 0.2), "0,3");
        assert_eq!(
            (tr.parse("1,5"), tr.parse("1.5"), tr.parse("x")),
            (Some(1.5), Some(1.5), None)
        );
    }
}

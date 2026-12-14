//! Languages of audio and subtitle tracks in their own words ("Русский", not "rus"), and
//! the player's preferred-language rules — `@ewe/shared` `languages.ts`, ported line for
//! line. The page asked `Intl.DisplayNames` for codes outside its table; here the table
//! is the whole answer (a code it does not know is shown as the code).

/// ISO 639-1 code → the language's own name, written the way a menu shows it.
const NATIVE: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("am", "አማርኛ"),
    ("ar", "العربية"),
    ("as", "অসমীয়া"),
    ("az", "Azərbaycanca"),
    ("be", "Беларуская"),
    ("bg", "Български"),
    ("bn", "বাংলা"),
    ("bo", "བོད་སྐད"),
    ("bs", "Bosanski"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("cy", "Cymraeg"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("es", "Español"),
    ("et", "Eesti"),
    ("eu", "Euskara"),
    ("fa", "فارسی"),
    ("fi", "Suomi"),
    ("fil", "Filipino"),
    ("fo", "Føroyskt"),
    ("fr", "Français"),
    ("ga", "Gaeilge"),
    ("gd", "Gàidhlig"),
    ("gl", "Galego"),
    ("gu", "ગુજરાતી"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("hy", "Հայերեն"),
    ("id", "Bahasa Indonesia"),
    ("is", "Íslenska"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("jv", "Basa Jawa"),
    ("ka", "ქართული"),
    ("kk", "Қазақ тілі"),
    ("km", "ខ្មែរ"),
    ("kn", "ಕನ್ನಡ"),
    ("ko", "한국어"),
    ("ku", "Kurdî"),
    ("ky", "Кыргызча"),
    ("la", "Latina"),
    ("lb", "Lëtzebuergesch"),
    ("lo", "ລາວ"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("mk", "Македонски"),
    ("ml", "മലയാളം"),
    ("mn", "Монгол"),
    ("mr", "मराठी"),
    ("ms", "Bahasa Melayu"),
    ("mt", "Malti"),
    ("my", "မြန်မာ"),
    ("nb", "Norsk bokmål"),
    ("ne", "नेपाली"),
    ("nl", "Nederlands"),
    ("nn", "Norsk nynorsk"),
    ("no", "Norsk"),
    ("or", "ଓଡ଼ିଆ"),
    ("pa", "ਪੰਜਾਬੀ"),
    ("pl", "Polski"),
    ("ps", "پښتو"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("si", "සිංහල"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("so", "Soomaali"),
    ("sq", "Shqip"),
    ("sr", "Српски"),
    ("sv", "Svenska"),
    ("sw", "Kiswahili"),
    ("ta", "தமிழ்"),
    ("te", "తెలుగు"),
    ("tg", "Тоҷикӣ"),
    ("th", "ไทย"),
    ("tk", "Türkmençe"),
    ("tl", "Tagalog"),
    ("tr", "Türkçe"),
    ("tt", "Татарча"),
    ("uk", "Українська"),
    ("ur", "اردو"),
    ("uz", "Oʻzbekcha"),
    ("vi", "Tiếng Việt"),
    ("yi", "ייִדיש"),
    ("yo", "Yorùbá"),
    ("zh", "中文"),
    ("zu", "isiZulu"),
];

/// The English names of the same codes (what `Intl.DisplayNames(['en'])` said): a
/// track titled "Russian" next to `rus` is not said twice.
const ENGLISH: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("am", "Amharic"),
    ("ar", "Arabic"),
    ("as", "Assamese"),
    ("az", "Azerbaijani"),
    ("be", "Belarusian"),
    ("bg", "Bulgarian"),
    ("bn", "Bangla"),
    ("bo", "Tibetan"),
    ("bs", "Bosnian"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("cy", "Welsh"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("es", "Spanish"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fil", "Filipino"),
    ("fo", "Faroese"),
    ("fr", "French"),
    ("ga", "Irish"),
    ("gd", "Scottish Gaelic"),
    ("gl", "Galician"),
    ("gu", "Gujarati"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hr", "Croatian"),
    ("hu", "Hungarian"),
    ("hy", "Armenian"),
    ("id", "Indonesian"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("jv", "Javanese"),
    ("ka", "Georgian"),
    ("kk", "Kazakh"),
    ("km", "Khmer"),
    ("kn", "Kannada"),
    ("ko", "Korean"),
    ("ku", "Kurdish"),
    ("ky", "Kyrgyz"),
    ("la", "Latin"),
    ("lb", "Luxembourgish"),
    ("lo", "Lao"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("mk", "Macedonian"),
    ("ml", "Malayalam"),
    ("mn", "Mongolian"),
    ("mr", "Marathi"),
    ("ms", "Malay"),
    ("mt", "Maltese"),
    ("my", "Burmese"),
    ("nb", "Norwegian Bokmål"),
    ("ne", "Nepali"),
    ("nl", "Dutch"),
    ("nn", "Norwegian Nynorsk"),
    ("no", "Norwegian"),
    ("or", "Odia"),
    ("pa", "Punjabi"),
    ("pl", "Polish"),
    ("ps", "Pashto"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("si", "Sinhala"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("so", "Somali"),
    ("sq", "Albanian"),
    ("sr", "Serbian"),
    ("sv", "Swedish"),
    ("sw", "Swahili"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("tg", "Tajik"),
    ("th", "Thai"),
    ("tk", "Turkmen"),
    ("tl", "Tagalog"),
    ("tr", "Turkish"),
    ("tt", "Tatar"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("uz", "Uzbek"),
    ("vi", "Vietnamese"),
    ("yi", "Yiddish"),
    ("yo", "Yoruba"),
    ("zh", "Chinese"),
    ("zu", "Zulu"),
];

/// ISO 639-2 (both the /T and the /B spelling) and retired codes → ISO 639-1.
const TO_TWO: &[(&str, &str)] = &[
    ("afr", "af"),
    ("alb", "sq"),
    ("amh", "am"),
    ("ara", "ar"),
    ("arm", "hy"),
    ("asm", "as"),
    ("aze", "az"),
    ("baq", "eu"),
    ("bel", "be"),
    ("ben", "bn"),
    ("bod", "bo"),
    ("bos", "bs"),
    ("bul", "bg"),
    ("bur", "my"),
    ("cat", "ca"),
    ("ces", "cs"),
    ("chi", "zh"),
    ("cym", "cy"),
    ("cze", "cs"),
    ("dan", "da"),
    ("deu", "de"),
    ("dut", "nl"),
    ("ell", "el"),
    ("eng", "en"),
    ("epo", "eo"),
    ("est", "et"),
    ("eus", "eu"),
    ("fao", "fo"),
    ("fas", "fa"),
    ("fin", "fi"),
    ("fra", "fr"),
    ("fre", "fr"),
    ("geo", "ka"),
    ("ger", "de"),
    ("gla", "gd"),
    ("gle", "ga"),
    ("glg", "gl"),
    ("gre", "el"),
    ("guj", "gu"),
    ("heb", "he"),
    ("hin", "hi"),
    ("hrv", "hr"),
    ("hun", "hu"),
    ("hye", "hy"),
    ("ice", "is"),
    ("ind", "id"),
    ("isl", "is"),
    ("ita", "it"),
    ("jav", "jv"),
    ("jpn", "ja"),
    ("kan", "kn"),
    ("kat", "ka"),
    ("kaz", "kk"),
    ("khm", "km"),
    ("kir", "ky"),
    ("kor", "ko"),
    ("kur", "ku"),
    ("lao", "lo"),
    ("lat", "la"),
    ("lav", "lv"),
    ("lit", "lt"),
    ("ltz", "lb"),
    ("mac", "mk"),
    ("mal", "ml"),
    ("mar", "mr"),
    ("may", "ms"),
    ("mkd", "mk"),
    ("mlt", "mt"),
    ("mon", "mn"),
    ("msa", "ms"),
    ("mya", "my"),
    ("nep", "ne"),
    ("nld", "nl"),
    ("nno", "nn"),
    ("nob", "nb"),
    ("nor", "no"),
    ("ori", "or"),
    ("pan", "pa"),
    ("per", "fa"),
    ("pol", "pl"),
    ("por", "pt"),
    ("pus", "ps"),
    ("ron", "ro"),
    ("rum", "ro"),
    ("rus", "ru"),
    ("sin", "si"),
    ("slk", "sk"),
    ("slo", "sk"),
    ("slv", "sl"),
    ("som", "so"),
    ("spa", "es"),
    ("sqi", "sq"),
    ("srp", "sr"),
    ("swa", "sw"),
    ("swe", "sv"),
    ("tam", "ta"),
    ("tat", "tt"),
    ("tel", "te"),
    ("tgk", "tg"),
    ("tgl", "tl"),
    ("tha", "th"),
    ("tib", "bo"),
    ("tuk", "tk"),
    ("tur", "tr"),
    ("ukr", "uk"),
    ("urd", "ur"),
    ("uzb", "uz"),
    ("vie", "vi"),
    ("wel", "cy"),
    ("yid", "yi"),
    ("yor", "yo"),
    ("zho", "zh"),
    ("zul", "zu"),
    // retired ISO 639-1 codes some old files still carry
    ("iw", "he"),
    ("in", "id"),
    ("ji", "yi"),
];

/// "No language" markers: undetermined, multiple, no linguistic content, uncoded.
const NONE: &[&str] = &["und", "mul", "zxx", "mis", "qaa", "xx", "none", "unknown"];

/// Regional spellings worth telling apart in a menu.
const VARIANTS: &[(&str, &str)] = &[
    ("zh-hans", "简体中文"),
    ("zh-cn", "简体中文"),
    ("zh-sg", "简体中文"),
    ("zh-hant", "繁體中文"),
    ("zh-tw", "繁體中文"),
    ("zh-hk", "繁體中文"),
    ("zh-mo", "繁體中文"),
    ("pt-br", "Português (Brasil)"),
    ("pt-pt", "Português (Portugal)"),
    ("es-419", "Español (Latinoamérica)"),
    ("es-mx", "Español (México)"),
    ("en-gb", "English (UK)"),
    ("en-us", "English (US)"),
    ("fr-ca", "Français (Canada)"),
];

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn normal(tag: &str) -> String {
    tag.trim().to_lowercase().replace('_', "-")
}

/// The base language of a tag as a short code: `eng` → `en`, `pt-BR` → `pt`, `ger` →
/// `de`, `fil` stays. `None` for no language (`und`, empty) or something that is not a
/// tag at all.
pub fn language_base(tag: Option<&str>) -> Option<String> {
    let lower = normal(tag?);
    let base = lower.split('-').next().unwrap_or("");
    let ok = (2..=3).contains(&base.len()) && base.chars().all(|c| c.is_ascii_lowercase());
    if !ok || NONE.contains(&base) {
        return None;
    }
    Some(lookup(TO_TWO, base).unwrap_or(base).to_string())
}

/// A language in its own words: `rus` → "Русский", `kat` → "ქართული", `ja` → "日本語",
/// `zh-TW` → "繁體中文". `None` when the tag names no language or the table does not
/// know it.
pub fn native_language_name(tag: Option<&str>) -> Option<String> {
    let base = language_base(tag)?;
    let lower = normal(tag?);
    for part in lower.split('-').skip(1) {
        if let Some(v) = lookup(VARIANTS, &format!("{base}-{part}")) {
            return Some(v.to_string());
        }
    }
    lookup(NATIVE, &base).map(str::to_string)
}

fn english_name(base: &str) -> Option<&'static str> {
    lookup(ENGLISH, base)
}

/// The line a track menu shows: "English", "Русский · Commentary", "Audio 2". The title
/// is dropped when it only repeats the language (`eng`, "English", "Russian", "Русский").
pub fn track_label(
    language: Option<&str>,
    title: Option<&str>,
    index: usize,
    noun: &str,
) -> String {
    let native = native_language_name(language);
    let base = language_base(language);
    let title = title.unwrap_or("").trim();
    let repeats = |text: &str| {
        let t = text.to_lowercase();
        let Some(base) = &base else { return false };
        t == language.unwrap_or("").trim().to_lowercase()
            || t == *base
            || t == native.as_deref().unwrap_or("").to_lowercase()
            || t == english_name(base).unwrap_or("").to_lowercase()
    };
    if let Some(name) = &native {
        return if title.is_empty() || repeats(title) {
            name.clone()
        } else {
            format!("{name} · {title}")
        };
    }
    if !title.is_empty() {
        return native_language_name(Some(title)).unwrap_or_else(|| title.to_string());
    }
    format!("{noun} {}", index + 1)
}

/// The system's language as a base code: `LANGUAGE` / `LC_ALL` / `LC_MESSAGES` / `LANG`
/// → "en", "ru", "ka" (what `navigator.languages` said in the WebKit app).
pub fn system_language(tags: &[String]) -> String {
    tags.iter()
        .find_map(|t| {
            // `ru_RU.UTF-8@euro` → `ru-RU`
            let t = t.split(['.', '@']).next().unwrap_or("");
            language_base(Some(t)).filter(|b| b != "c" && b != "posix")
        })
        .unwrap_or_else(|| "en".to_string())
}

/// The environment's languages, most important first (`LANGUAGE` is a colon list).
pub fn env_languages() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(list) = std::env::var("LANGUAGE") {
        out.extend(
            list.split(':')
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        );
    }
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(key)
            && !v.is_empty()
        {
            out.push(v);
        }
    }
    out
}

/// A preference as stored: `auto` (the system's language), `off` (subtitles only) or a code.
pub fn is_language_preference(value: &str, allow_off: bool) -> bool {
    match value {
        "auto" => true,
        "off" => allow_off,
        v => language_base(Some(v)).as_deref() == Some(v),
    }
}

/// The language a preference asks for, or `None` for "off".
pub fn wanted_language(preference: &str, system: &str) -> Option<String> {
    match preference {
        "off" => None,
        "auto" => Some(language_base(Some(system)).unwrap_or_else(|| "en".to_string())),
        p => language_base(Some(p)),
    }
}

/// The first track in the wanted language, if any.
pub fn preferred_track<'a, T>(
    tracks: &'a [T],
    language_of: impl Fn(&T) -> Option<&str>,
    wanted: Option<&str>,
) -> Option<&'a T> {
    let wanted = wanted?;
    tracks
        .iter()
        .find(|t| language_base(language_of(t)).as_deref() == Some(wanted))
}

/// Whether subtitles in `subtitles` should come on by themselves: not when they are
/// off, and not when the sound is already in that language (an English film for an
/// English reader). Unknown audio counts as foreign — most files carry no language tag.
pub fn wants_subtitles(subtitles: Option<&str>, audio: Option<&str>) -> bool {
    let Some(subtitles) = subtitles else {
        return false;
    };
    match language_base(audio) {
        None => true,
        Some(spoken) => spoken != subtitles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bases_and_native_names() {
        assert_eq!(language_base(Some("eng")).as_deref(), Some("en"));
        assert_eq!(language_base(Some("pt-BR")).as_deref(), Some("pt"));
        assert_eq!(language_base(Some("ger")).as_deref(), Some("de"));
        assert_eq!(language_base(Some("fil")).as_deref(), Some("fil"));
        assert_eq!(language_base(Some("und")), None);
        assert_eq!(language_base(Some("")), None);
        assert_eq!(language_base(Some("English")), None);
        assert_eq!(language_base(None), None);
        assert_eq!(
            native_language_name(Some("rus")).as_deref(),
            Some("Русский")
        );
        assert_eq!(
            native_language_name(Some("kat")).as_deref(),
            Some("ქართული")
        );
        assert_eq!(
            native_language_name(Some("zh-TW")).as_deref(),
            Some("繁體中文")
        );
        assert_eq!(
            native_language_name(Some("pt_BR")).as_deref(),
            Some("Português (Brasil)")
        );
        assert_eq!(native_language_name(Some("iw")).as_deref(), Some("עברית"));
    }

    #[test]
    fn track_labels_drop_a_title_that_repeats_the_language() {
        assert_eq!(
            track_label(Some("eng"), Some("English"), 0, "Audio"),
            "English"
        );
        assert_eq!(
            track_label(Some("rus"), Some("Russian"), 0, "Audio"),
            "Русский"
        );
        assert_eq!(
            track_label(Some("rus"), Some("Commentary"), 1, "Audio"),
            "Русский · Commentary"
        );
        assert_eq!(track_label(Some("eng"), Some("eng"), 0, "Audio"), "English");
        assert_eq!(track_label(None, Some("Director"), 2, "Audio"), "Director");
        assert_eq!(track_label(None, Some("fr"), 2, "Audio"), "Français");
        assert_eq!(
            track_label(Some("und"), None, 1, "Subtitles"),
            "Subtitles 2"
        );
    }

    #[test]
    fn preferences() {
        assert_eq!(system_language(&["ru_RU.UTF-8".into()]), "ru");
        assert_eq!(
            system_language(&["C.UTF-8".into(), "ka_GE.UTF-8".into()]),
            "ka"
        );
        assert_eq!(system_language(&[]), "en");
        assert!(is_language_preference("auto", false));
        assert!(!is_language_preference("off", false));
        assert!(is_language_preference("off", true));
        assert!(is_language_preference("ru", false));
        assert!(!is_language_preference("rus", false));
        assert_eq!(wanted_language("auto", "ka").as_deref(), Some("ka"));
        assert_eq!(wanted_language("off", "ka"), None);
        assert_eq!(wanted_language("de", "ka").as_deref(), Some("de"));
        let tracks = ["eng", "rus", "fra"];
        assert_eq!(
            preferred_track(&tracks, |t| Some(*t), Some("ru")),
            Some(&"rus")
        );
        assert_eq!(preferred_track(&tracks, |t| Some(*t), None), None);
        assert!(wants_subtitles(Some("en"), None));
        assert!(!wants_subtitles(Some("en"), Some("eng")));
        assert!(wants_subtitles(Some("en"), Some("rus")));
        assert!(!wants_subtitles(None, Some("rus")));
    }
}

//! Códigos de idioma de cada motor.

pub(crate) fn lang_google(code: &str) -> &str {
    match code {
        "por" => "pt", "eng" => "en", "spa" => "es", "fra" => "fr", "deu" => "de", "ita" => "it", "jpn" => "ja", "kor" => "ko",
        "zho" => "zh-CN", "rus" => "ru", "ara" => "ar", "hin" => "hi", "tur" => "tr", "pol" => "pl", "nld" => "nl", "swe" => "sv",
        "nor" => "no", "dan" => "da", "fin" => "fi", "ces" => "cs", "hun" => "hu", "ell" => "el", "heb" => "iw", "tha" => "th",
        "vie" => "vi", "ind" => "id", "ukr" => "uk", "ron" => "ro", other => other,
    }
}

pub(crate) fn lang_deepl(code: &str) -> Option<&'static str> {
    Some(match code {
        "por" => "PT-BR", "eng" => "EN-US", "spa" => "ES", "fra" => "FR", "deu" => "DE", "ita" => "IT", "jpn" => "JA", "kor" => "KO",
        "zho" => "ZH", "rus" => "RU", "ara" => "AR", "tur" => "TR", "pol" => "PL", "nld" => "NL", "swe" => "SV", "nor" => "NB",
        "dan" => "DA", "fin" => "FI", "ces" => "CS", "hun" => "HU", "ell" => "EL", "ukr" => "UK", "ron" => "RO", "ind" => "ID",
        _ => return None,
    })
}

pub(crate) fn lang_name(code: &str) -> String {
    match code {
        "por" => "Brazilian Portuguese", "eng" => "English", "spa" => "Spanish", "fra" => "French", "deu" => "German", "ita" => "Italian",
        "jpn" => "Japanese", "kor" => "Korean", "zho" => "Simplified Chinese", "rus" => "Russian", "ara" => "Arabic", "hin" => "Hindi",
        "tur" => "Turkish", "pol" => "Polish", "nld" => "Dutch", "swe" => "Swedish", "nor" => "Norwegian", "dan" => "Danish",
        "fin" => "Finnish", "ces" => "Czech", "hun" => "Hungarian", "ell" => "Greek", "heb" => "Hebrew", "tha" => "Thai",
        "vie" => "Vietnamese", "ind" => "Indonesian", "ukr" => "Ukrainian", "ron" => "Romanian",
        other => other,
    }
    .to_string()
}

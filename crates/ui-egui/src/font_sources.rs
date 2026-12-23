//! 한국어판: 누락된 글꼴이 무료로 받을 수 있는 글꼴인지, 유료 글꼴인지 이름으로 가린다.
//! 프로그램이 글꼴을 내려받지는 않는다. 무료 글꼴은 공식 배포 페이지만 열어 준다.

/// 글꼴을 어디서 구할 수 있는지.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontSource {
    /// 무료 배포 글꼴: 공식 배포 페이지 주소.
    Free(&'static str),
    /// 돈을 내야 쓰는 글꼴(Adobe·산돌·윤디자인 등).
    Paid,
    /// 이름만으로는 알 수 없다.
    Unknown,
}

/// 무료 글꼴: 이름 앞부분(소문자, 띄어쓰기·하이픈 무시)과 공식 배포 페이지.
const FREE: &[(&str, &str)] = &[
    ("notosanskr", "https://fonts.google.com/noto/specimen/Noto+Sans+KR"),
    ("notoserifkr", "https://fonts.google.com/noto/specimen/Noto+Serif+KR"),
    ("notosanscjk", "https://github.com/notofonts/noto-cjk"),
    ("notoserifcjk", "https://github.com/notofonts/noto-cjk"),
    ("sourcehansans", "https://github.com/adobe-fonts/source-han-sans"),
    ("sourcehanserif", "https://github.com/adobe-fonts/source-han-serif"),
    ("본고딕", "https://github.com/adobe-fonts/source-han-sans"),
    ("본명조", "https://github.com/adobe-fonts/source-han-serif"),
    ("nanum", "https://hangeul.naver.com/font"),
    ("나눔", "https://hangeul.naver.com/font"),
    ("pretendard", "https://github.com/orioncactus/pretendard"),
    ("spoqahansans", "https://spoqa.github.io/spoqa-han-sans/"),
    ("ibmplexsanskr", "https://fonts.google.com/specimen/IBM+Plex+Sans+KR"),
    ("roboto", "https://fonts.google.com/specimen/Roboto"),
    ("opensans", "https://fonts.google.com/specimen/Open+Sans"),
    ("montserrat", "https://fonts.google.com/specimen/Montserrat"),
    ("lato", "https://fonts.google.com/specimen/Lato"),
    ("oswald", "https://fonts.google.com/specimen/Oswald"),
    ("poppins", "https://fonts.google.com/specimen/Poppins"),
];

/// 유료 글꼴: 이름 앞부분(소문자, 띄어쓰기·하이픈 무시).
const PAID: &[&str] = &[
    "adobe", "myriad", "minion", "kozuka", "sandoll", "산돌", "sd", "yoon", "윤고딕", "윤명조", "rix", "helvetica", "futura",
    "avenir", "gotham", "proximanova", "frutiger", "univers", "din", "garamond", "hy", "한양",
];

fn squash(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '_').flat_map(char::to_lowercase).collect()
}

/// `family`(글꼴 패밀리 이름)를 어디서 구할 수 있는지.
pub(crate) fn source_of(family: &str) -> FontSource {
    let key = squash(family);
    if key.is_empty() {
        return FontSource::Unknown;
    }
    if let Some((_, url)) = FREE.iter().find(|(p, _)| key.starts_with(p)) {
        return FontSource::Free(url);
    }
    // "SD"·"HY"·"DIN"처럼 짧은 앞부분은 뒤에 영문 대문자가 이어지는 원래 이름에서만 맞춘다(SD 산돌고딕, HY 견고딕 등).
    let short_ok = |p: &str| {
        if p.chars().count() > 3 {
            return true;
        }
        let rest: String = family.chars().filter(|c| !c.is_whitespace()).skip(p.chars().count()).take(1).collect();
        family.trim_start().to_lowercase().starts_with(p) && rest.chars().next().is_none_or(|c| !c.is_ascii_lowercase())
    };
    if PAID.iter().any(|p| key.starts_with(p) && short_ok(p)) {
        return FontSource::Paid;
    }
    FontSource::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_fonts_are_sorted() {
        assert_eq!(source_of("Adobe Myungjo Std"), FontSource::Paid);
        assert_eq!(source_of("Noto Sans KR"), FontSource::Free("https://fonts.google.com/noto/specimen/Noto+Sans+KR"));
        assert_eq!(source_of("NanumGothic"), FontSource::Free("https://hangeul.naver.com/font"));
        assert_eq!(source_of("SD Gothic Neo"), FontSource::Paid);
        assert_eq!(source_of("HYGothic-Extra"), FontSource::Paid);
        assert_eq!(source_of("Sdfoo"), FontSource::Unknown);
        assert_eq!(source_of("Dinamo"), FontSource::Unknown);
        assert_eq!(source_of("Something"), FontSource::Unknown);
    }
}

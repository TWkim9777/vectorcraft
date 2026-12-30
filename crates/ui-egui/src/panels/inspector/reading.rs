//! 글자 인식이 읽은 글 다듬기: 여러 크기로 읽은 줄 가운데 나은 것을 고르고, 글자 인식이 자주 틀리는 자리를 고치거나 표시한다.
//!
//! 법정 문구를 다루므로 두 가지를 지킨다. 고친 글자와 의심스러운 글자는 모두 [`Mark`]로 남겨 화면에 색으로 보인다. 그리고 한글로만
//! 읽힌 낱말은 라벨에 실제로 찍힌 오타일 수 있으므로 고치지 않고 의심 표시만 한다.

use std::ops::Range;

/// 다듬은 글의 한 자리: 고쳤거나(`was`가 있다) 의심스러운(`was`가 없다) 곳.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mark {
    /// 글에서의 바이트 범위.
    pub range: Range<usize>,
    /// 고치기 전에 읽은 글.
    pub was: Option<String>,
    /// 의심스러운 낱말과 닮은 표시사항 낱말.
    pub like: Option<&'static str>,
}

/// 표시사항에 흔한 낱말. 숫자·영문·낱자가 섞여 읽힌 낱말을 이것과 견주어 고친다. 어느 회사나 쓰는 법정 용어·원재료·나라 이름만 둔다.
const WORDS: &[&str] = &[
    "제품명",
    "식품유형",
    "기타주류",
    "과실주",
    "발포주",
    "맥주",
    "알코올",
    "에탄올",
    "함량",
    "내용량",
    "원재료명",
    "원산지",
    "정제수",
    "보리맥아",
    "밀맥아",
    "맥아",
    "보리",
    "호밀",
    "귀리",
    "이산화탄소",
    "탄산가스",
    "효모",
    "홉추출물",
    "홉펠렛",
    "외국산",
    "국내산",
    "국산",
    "미국",
    "독일",
    "호주",
    "캐나다",
    "네덜란드",
    "슬로베니아",
    "체코",
    "뉴질랜드",
    "벨기에",
    "영국",
    "프랑스",
    "덴마크",
    "핀란드",
    "이탈리아",
    "스페인",
    "중국",
    "베트남",
    "영양강화제",
    "산도조절제",
    "산화방지제",
    "보존료",
    "감미료",
    "착색료",
    "유화제",
    "안정제",
    "증점제",
    "향료제제",
    "천연향료",
    "합성향료",
    "해바라기레시틴",
    "대두레시틴",
    "아스코브산나트륨",
    "비타민",
    "구연산",
    "젖산",
    "인산",
    "덱스트린",
    "설탕",
    "과당",
    "포도당",
    "농축액",
    "추출물",
    "분말",
    "복숭아",
    "우유",
    "메밀",
    "땅콩",
    "대두",
    "토마토",
    "호두",
    "아황산류",
    "알레르기",
    "제조시설",
    "혼입",
    "가능성",
    "업소명",
    "소재지",
    "제조원",
    "판매원",
    "유통전문판매원",
    "수입원",
    "보관방법",
    "직사광선",
    "서늘한",
    "포장재질",
    "폴리에틸렌",
    "유리병",
    "알루미늄",
    "품질유지기한",
    "유통기한",
    "소비기한",
    "제조일자",
    "제조연월일",
    "병입일로부터",
    "캔입일로부터",
    "제조일로부터",
    "소비자상담실",
    "고객상담실",
    "반품",
    "교환",
    "구입처",
    "불량식품",
    "신고",
    "국번없이",
    "국번",
    "청소년보호법",
    "미만",
    "판매금지",
    "지나친",
    "음주",
    "경고",
    "임신",
    "기형",
    "뇌졸중",
    "기억력",
    "손상",
    "치매",
    "간암",
    "위암",
    "발암물질",
    "일으킵니다",
];

/// 한 글자와 그 표시.
#[derive(Clone, Debug)]
struct Cell {
    ch: char,
    state: State,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Sure,
    Odd(Option<&'static str>),
    /// 고쳤다: 고치기 전의 글.
    Fixed(String),
}

/// 같은 줄들을 여러 번 읽은 결과(`readings[몇 번째 읽기][줄]`)를 한 글로 만든다. 첫 읽기가 기준이고, 빈 줄은 뺀다.
pub(super) fn combine(readings: &[Vec<String>]) -> (String, Vec<Mark>) {
    let rows = readings.iter().map(Vec::len).max().unwrap_or(0);
    let (mut text, mut marks) = (String::new(), Vec::new());
    for row in 0..rows {
        let read: Vec<&str> = readings.iter().filter_map(|r| r.get(row)).map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let cells = clean(pick(&read));
        if cells.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        write_line(cells, &mut text, &mut marks);
    }
    (text, marks)
}

/// 글이 `before`에서 `after`로 바뀐 뒤에도 맞는 표시만 남긴다: 바뀐 자리에 걸친 것은 사용자가 손댄 곳이다.
pub(super) fn keep_marks(marks: &mut Vec<Mark>, before: &str, after: &str) {
    let head = before.chars().zip(after.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (rest_b, rest_a) = (&before[head..], &after[head..]);
    let tail = rest_b.chars().rev().zip(rest_a.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let end = before.len() - tail;
    marks.retain_mut(|m| {
        if m.range.end <= head {
            return true;
        }
        if m.range.start < end {
            return false;
        }
        m.range = after.len() - (before.len() - m.range.start)..after.len() - (before.len() - m.range.end);
        true
    });
}

/// 여러 번 읽은 한 줄에서 이상한 글자가 가장 적은 것을 고르고, 나머지 읽기의 절반 넘게 다르게 읽은 글자를 의심으로 표시한다.
fn pick(read: &[&str]) -> Vec<Cell> {
    let line = |l: &str| l.chars().map(|ch| Cell { ch, state: State::Sure }).collect::<Vec<_>>();
    let odd = |l: &str| odd_at(&line(l)).len();
    // 같은 점수면 앞선 읽기.
    let Some((best, _)) = read.iter().enumerate().min_by_key(|(k, l)| (odd(l), *k)) else { return Vec::new() };
    let mut cells = line(read[best]);
    let others: Vec<Vec<char>> =
        read.iter().enumerate().filter(|(k, _)| *k != best).map(|(_, l)| l.chars().filter(|c| !c.is_whitespace()).collect()).collect();
    if others.is_empty() {
        return cells;
    }
    let solid: Vec<usize> = (0..cells.len()).filter(|i| !cells[*i].ch.is_whitespace()).collect();
    let mine: Vec<char> = solid.iter().map(|i| cells[*i].ch).collect();
    let mut agree = vec![0usize; mine.len()];
    for other in &others {
        for k in common(&mine, other) {
            agree[k] += 1;
        }
    }
    for (k, at) in solid.into_iter().enumerate() {
        if agree[k] * 2 < others.len() {
            cells[at].state = State::Odd(None);
        }
    }
    cells
}

/// `a`와 `b`의 가장 긴 공통 글자열에 드는 `a`의 자리.
fn common(a: &[char], b: &[char]) -> Vec<usize> {
    let wide = b.len() + 1;
    let mut best = vec![0u32; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i * wide + j] = if a[i] == b[j] { best[(i + 1) * wide + j + 1] + 1 } else { best[(i + 1) * wide + j].max(best[i * wide + j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(i);
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * wide + j] >= best[i * wide + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// 글자 인식이 음절에서 떼어 낸 홀소리로 읽히는 글자: 한자 卜, 가타카나 ト, 세로줄도 나온다.
fn lone_vowel(c: char) -> Option<char> {
    match c {
        'ㅏ' | '卜' | 'ト' => Some('아'),
        'ㅑ' => Some('야'),
        'ㅓ' | '十' => Some('어'),
        'ㅕ' => Some('여'),
        'ㅣ' | '|' | '丨' => Some('이'),
        _ => None,
    }
}

/// 한글 줄에서 이상한 글자의 자리: 홀로 선 낱자, 한글에 붙은 0으로 시작하는 수, 한글 사이에 낀 수, 한글에 붙은 H·B·I, 짝 없는 작은따옴표.
fn odd_at(cells: &[Cell]) -> Vec<usize> {
    let ch = |i: usize| cells.get(i).map(|c| c.ch);
    let is_hangul = |c: Option<char>| c.is_some_and(hangul);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = ch(i) {
        let before = i.checked_sub(1).and_then(ch);
        if c.is_ascii_digit() {
            let end = (i..).find(|k| !ch(*k).is_some_and(|c| c.is_ascii_digit())).unwrap_or(i + 1);
            let after = ch(end);
            let stray = c == '0' && (is_hangul(after) || (end - i == 1 && is_hangul(before)));
            let between = is_hangul(before) && (is_hangul(after) || (after == Some(' ') && is_hangul(ch(end + 1))));
            if stray || between {
                out.extend(i..end);
            }
            i = end;
            continue;
        }
        let odd = lone_vowel(c).is_some()
            || ('ㄱ'..='ㅣ').contains(&c)
            || (matches!(c, 'H' | 'B' | 'I' | 'l') && !before.is_some_and(|b| b.is_ascii_alphabetic()) && lone_letter(cells, i))
            || (c == '!' && is_hangul(before) && matches!(ch(i + 1), Some('\'' | '’' | ',')));
        if odd {
            out.push(i);
        }
        i += 1;
    }
    out
}

/// `i`의 영문자가 한글에 붙었거나, 한글에서 한 칸 떨어져 홀로 섰다.
fn lone_letter(cells: &[Cell], i: usize) -> bool {
    let ch = |i: usize| cells.get(i).map(|c| c.ch);
    if ch(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let near =
        |a: Option<char>, b: Option<char>| a.is_some_and(hangul) || (a == Some(' ') && b.is_some_and(|c| hangul(c) || matches!(c, 'B' | 'I' | 'l')));
    near(i.checked_sub(1).and_then(ch), i.checked_sub(2).and_then(ch)) || near(ch(i + 1), ch(i + 2))
}

/// 고칠 수 있는 자리는 고치고, 남은 이상한 자리는 의심으로 표시한다.
fn clean(mut cells: Vec<Cell>) -> Vec<Cell> {
    // 한글이 없는 줄(전화번호·영문)은 건드리지 않는다.
    if !cells.iter().any(|c| hangul(c.ch)) {
        return cells;
    }
    fix_vowels(&mut cells);
    fix_words(&mut cells);
    // 낱말을 고친 뒤에: '맥0ㅏ' 뒤의 따옴표도 한글 뒤의 것이 된다.
    fix_commas(&mut cells);
    for i in odd_at(&cells) {
        if cells[i].state == State::Sure {
            cells[i].state = State::Odd(None);
        }
    }
    doubt_words(&mut cells);
    cells
}

/// 한글이나 닫는 괄호 뒤의 짝 없는 작은따옴표는 쉼표를 잘못 읽은 것이다.
fn fix_commas(cells: &mut [Cell]) {
    let quote = |c: char| matches!(c, '\'' | '’' | '‘' | '`');
    let mut open = false;
    for i in 0..cells.len() {
        if !quote(cells[i].ch) {
            continue;
        }
        let after_word = i.checked_sub(1).is_some_and(|k| hangul(cells[k].ch) || matches!(cells[k].ch, ')' | '!'));
        if !after_word {
            open = true;
        } else if open {
            open = false;
        } else {
            cells[i] = Cell { ch: ',', state: State::Fixed(cells[i].ch.to_string()) };
        }
    }
}

/// 떨어져 읽힌 '0 ㅏ'를 '아'로 붙인다. '01'은 '이'일 수도 '미'일 수도 있어서 여기서는 고치지 않는다.
fn fix_vowels(cells: &mut Vec<Cell>) {
    let mut i = 0;
    while i < cells.len() {
        if matches!(cells[i].ch, '0' | 'O' | 'o' | 'ㅇ' | '〇') && !i.checked_sub(1).is_some_and(|k| cells[k].ch.is_ascii_alphanumeric()) {
            let at = if cells.get(i + 1).is_some_and(|c| c.ch == ' ') { i + 2 } else { i + 1 };
            if let Some(whole) = cells.get(at).and_then(|c| lone_vowel(c.ch)) {
                let was = cells[i..=at].iter().map(|c| c.ch).collect();
                cells.splice(i..=at, [Cell { ch: whole, state: State::Fixed(was) }]);
            }
        }
        i += 1;
    }
}

/// 이상한 글자가 든 낱말을 닮은 표시사항 낱말로 바꾼다. 가장 닮은 것부터, 겹치지 않게.
fn fix_words(cells: &mut Vec<Cell>) {
    while let Some((range, word)) = likest(cells, true) {
        let was: String = cells[range.clone()].iter().map(|c| c.ch).collect();
        let new: Vec<Cell> = word.chars().map(|ch| Cell { ch, state: State::Fixed(was.clone()) }).collect();
        cells.splice(range, new);
    }
}

/// 한글로만 읽혔지만 긴 표시사항 낱말과 낱자 하나만 다른 것을 의심으로 표시한다.
fn doubt_words(cells: &mut [Cell]) {
    while let Some((range, word)) = likest(cells, false) {
        for c in &mut cells[range] {
            c.state = State::Odd(Some(word));
        }
    }
}

/// 표시사항 낱말과 가장 닮은 자리. `odd`면 이상한 글자가 든 자리, 아니면 확실하다고 본 한글만으로 된 자리에서 찾는다.
fn likest(cells: &[Cell], odd: bool) -> Option<(Range<usize>, &'static str)> {
    let strange = odd_at(cells);
    let solid: Vec<usize> = (0..cells.len()).filter(|i| cells[*i].ch != ' ').collect();
    let part = |i: usize| {
        let c = &cells[i];
        if odd {
            !matches!(c.state, State::Fixed(_)) && (c.ch.is_alphanumeric() || lone_vowel(c.ch).is_some())
        } else {
            !matches!(c.state, State::Fixed(_) | State::Odd(Some(_))) && hangul(c.ch)
        }
    };
    let mut best: Option<(f32, usize, Range<usize>, &'static str)> = None;
    for word in WORDS {
        let n = word.chars().count();
        if !odd && n < 4 {
            continue;
        }
        let want = letters(word.chars());
        let lens = if odd { n.saturating_sub(1).max(2)..=n + 3 } else { n..=n };
        for len in lens {
            for at in solid.windows(len) {
                let (first, last) = (at[0], at[len - 1]);
                if !at.iter().all(|i| part(*i)) || (odd && !at.iter().any(|i| strange.contains(i))) {
                    continue;
                }
                // 이어진 수의 가운데를 자르지 않는다: 12번지의 2.
                let digit = |i: Option<usize>| i.and_then(|i| cells.get(i)).is_some_and(|c| c.ch.is_ascii_digit());
                if (digit(Some(first)) && digit(first.checked_sub(1))) || (digit(Some(last)) && digit(Some(last + 1))) {
                    continue;
                }
                let far = distance(&letters(at.iter().map(|i| cells[*i].ch)), &want);
                let near = if odd { far <= 0.16 * want.len() as f32 } else { far > 0.0 && far <= 1.0 };
                // 이미 그 낱말이면 고칠 것이 없다.
                if !near || (odd && far == 0.0) {
                    continue;
                }
                let better = best.as_ref().is_none_or(|(b, long, ..)| want.len() > *long || (want.len() == *long && far < *b));
                if better {
                    best = Some((far, want.len(), first..last + 1, word));
                }
            }
        }
    }
    best.map(|(_, _, range, word)| (range, word))
}

/// 음절을 낱자로 푼다. 음절이 아닌 글자는 그대로 두고, 홀로 선 홀소리는 한 꼴로 모은다.
fn letters(text: impl Iterator<Item = char>) -> Vec<char> {
    const FIRST: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
    const LAST: [char; 28] = [
        ' ', 'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ', 'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ',
        'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
    ];
    let mut out = Vec::new();
    for c in text {
        if hangul(c) {
            let n = c as usize - '가' as usize;
            out.push(FIRST[n / 588]);
            out.extend(char::from_u32('ㅏ' as u32 + (n % 588 / 28) as u32));
            if n % 28 > 0 {
                out.push(LAST[n % 28]);
            }
        } else {
            out.push(match lone_vowel(c) {
                Some('아') => 'ㅏ',
                Some('이') => 'ㅣ',
                Some('어') => 'ㅓ',
                _ => c,
            });
        }
    }
    out
}

/// 낱자 차례 `read`를 `want`로 만드는 데 드는 값: 모양이 닮아 자주 바뀌는 것은 싸다.
fn distance(read: &[char], want: &[char]) -> f32 {
    let vowel = |c: char| ('ㅏ'..='ㅣ').contains(&c);
    let swap = |r: char, w: char| match (r, w) {
        _ if r == w => 0.0,
        ('0' | 'O' | 'o', 'ㅇ' | 'ㅁ') | ('1' | 'I' | 'l', 'ㅣ') | ('7', 'ㄱ') | ('H' | 'B', 'ㅂ') => 0.3,
        _ if vowel(r) && vowel(w) => 0.6,
        _ => 1.0,
    };
    // '7 한'은 '기한'의 ㄱ과 ㅣ가 한 글자로 읽힌 것이다: 빠진 ㅣ만 싸다.
    let missing = |w: char| if w == 'ㅣ' { 0.6 } else { 1.0 };
    let mut row = vec![0.0_f32];
    for w in want {
        row.push(row[row.len() - 1] + missing(*w));
    }
    for r in read {
        let mut corner = row[0];
        row[0] += 1.0;
        for (k, w) in want.iter().enumerate() {
            let here = (corner + swap(*r, *w)).min(row[k + 1] + 1.0).min(row[k] + missing(*w));
            corner = std::mem::replace(&mut row[k + 1], here);
        }
    }
    row.last().copied().unwrap_or_default()
}

/// 한 줄을 글에 붙이고, 이어진 같은 표시를 하나로 묶어 남긴다.
fn write_line(cells: Vec<Cell>, text: &mut String, marks: &mut Vec<Mark>) {
    let mut last = State::Sure;
    for Cell { ch, state } in cells {
        let start = text.len();
        text.push(ch);
        if state != State::Sure {
            match marks.last_mut() {
                Some(m) if last == state && m.range.end == start => m.range.end = text.len(),
                _ => {
                    let (was, like) = match &state {
                        State::Fixed(was) => (Some(was.clone()), None),
                        State::Odd(like) => (None, *like),
                        State::Sure => (None, None),
                    };
                    marks.push(Mark { range: start..text.len(), was, like });
                }
            }
        }
        last = state;
    }
}

#[cfg(test)]
mod tests {
    use super::{Mark, combine, keep_marks};

    fn once(line: &str) -> (String, Vec<(String, Option<String>, Option<&'static str>)>) {
        let (text, marks) = combine(&[vec![line.to_owned()]]);
        let marks = marks.into_iter().map(|m| (text[m.range].to_owned(), m.was, m.like)).collect();
        (text, marks)
    }

    #[test]
    fn letters_split_off_a_syllable_are_put_back_and_marked() {
        for (read, fixed) in [
            ("정제수, 보리맥0ㅏ", "정제수, 보리맥아"),
            ("정제수, 보리맥0 卜", "정제수, 보리맥아"),
            ("가나0ㅏ다", "가나아다"),
            ("01산화탄소", "이산화탄소"),
            ("(01국, 독일)", "(미국, 독일)"),
            ("보리맥0ㅏ' 홉", "보리맥아, 홉"),
            ("품질유지7 한: 1년", "품질유지기한: 1년"),
            ("소B I자상담실", "소비자상담실"),
            ("해바라71레시틴", "해바라기레시틴"),
        ] {
            let (text, marks) = once(read);
            assert_eq!(text, fixed, "{read}");
            assert!(marks.iter().any(|m| m.1.is_some()), "{read}: 고친 자리는 표시가 남는다: {marks:?}");
        }
    }

    #[test]
    fn a_stray_quote_after_a_word_is_a_comma() {
        assert_eq!(once("독일' 호주' 등").0, "독일, 호주, 등");
        assert_eq!(once("'하늘' 맥주").0, "'하늘' 맥주", "짝이 맞는 따옴표는 그대로");
    }

    #[test]
    fn numbers_and_letters_that_belong_stay() {
        for line in [
            "알코올 4.3%, 500ml",
            "하늘로 12번지",
            "02-000-0000",
            "비타민C, L-아스코브산나트륨",
            "19세 미만",
            "제조일로부터 1년",
            "뚜껑(내면)PE",
            "국번없이 1399",
        ] {
            assert_eq!(once(line), (line.to_owned(), vec![]), "{line}");
        }
    }

    /// 라벨에 실제로 찍힌 오타를 고쳐 버리면 검수가 틀린다: 한글로만 읽힌 낱말은 표시만 한다.
    #[test]
    fn a_word_read_in_hangul_is_only_doubted() {
        assert_eq!(once("직시광선을 피하고"), ("직시광선을 피하고".into(), vec![("직시광선".into(), None, Some("직사광선"))]));
    }

    #[test]
    fn what_no_word_explains_is_marked_and_left() {
        let (text, marks) = once("가나다라H 마바");
        assert_eq!(text, "가나다라H 마바");
        assert_eq!(marks, vec![("H".into(), None, None)]);
        assert_eq!(once("(01나라 다라)").0, "(01나라 다라)");
    }

    #[test]
    fn the_cleanest_reading_wins_and_disagreements_are_marked() {
        let read = |l: &str| vec![l.to_owned()];
        let (text, marks) = combine(&[read("하늘0ㅏ래 맑은 물"), read("하늘아래 맑은 물"), read("하늘아래 밝은 물")]);
        assert_eq!(text, "하늘아래 맑은 물");
        assert!(marks.is_empty(), "둘이 같으면 믿는다: {marks:?}");
        let (text, marks) = combine(&[read("맑은 물"), read("밝은 물")]);
        assert_eq!((text.as_str(), marks.len()), ("맑은 물", 1));
    }

    #[test]
    fn typing_keeps_the_marks_it_does_not_touch() {
        let mark = |range| Mark { range, was: None, like: None };
        let mut marks = vec![mark(0..3), mark(6..9)];
        keep_marks(&mut marks, "가나다", "가라마다");
        assert_eq!(marks, vec![mark(0..3), mark(9..12)]);
        keep_marks(&mut marks, "가라마다", "라마다");
        assert_eq!(marks, vec![mark(6..9)]);
    }
}

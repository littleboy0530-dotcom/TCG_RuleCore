use crate::card::DefId;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 덱 = 마법사 카드 1장 + 실제로 섞어서 뽑는 카드들
/// 마법사는 덱에 섞이지 않고, 게임 시작 시 플레이어의 전투 개체(hero)가 된다.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Deck {
    pub wizard: DefId,         // Kind::Player 카드
    pub contents: Vec<DefId>,
}

impl Deck {
    pub fn new(wizard: DefId, contents: Vec<DefId>) -> Deck {
        Deck { wizard, contents }
    }

    /// 덱 코드: 첫 번째 ID가 마법사, 나머지가 contents
    pub fn to_code(&self) -> String {
        let mut ids = Vec::with_capacity(self.contents.len() + 1);
        ids.push(self.wizard);
        ids.extend_from_slice(&self.contents);
        encoding_deck_code(&ids)
    }

    pub fn from_code(code: &str) -> Result<Deck, DeckCodeError> {
        let mut ids = decoding_deck_code(code)?;
        if ids.is_empty() {
            return Err(DeckCodeError::MissingWizard);
        }
        let contents = ids.split_off(1);
        Ok(Deck { wizard: ids[0], contents })
    }
}

/// 덱 코드 형식
/// - DefId(16비트) 3개를 48비트 블록 하나로 묶고, 6비트씩 잘라 Base64 글자 8개로 쓴다.
/// - 마지막 블록이 3개를 못 채우면 빈 칸을 0으로 채우고, 채운 칸 수만큼 끝에 '='를 붙인다.
/// - 덱의 순서를 그대로 보존한다.
#[derive(Debug, PartialEq, Eq)]
pub enum DeckCodeError {
    InvalidLength,     // 본문이 8글자 단위가 아니거나 '='가 3개 이상
    InvalidChar(char), // Base64 글자가 아님
    InvalidPadding,    // '='로 표시된 빈 칸에 0이 아닌 값이 들어 있음
    MissingWizard,     // 덱 코드가 비어 있어 마법사가 없음
}

const IDS_PER_BLOCK: usize = 3;
const CHARS_PER_BLOCK: usize = 8;

pub fn encoding_deck_code(deck: &[DefId]) -> String {
    let mut result = String::with_capacity(deck.len().div_ceil(IDS_PER_BLOCK) * CHARS_PER_BLOCK + 2);

    for chunk in deck.chunks(IDS_PER_BLOCK) {
        // DefId 3개 → 48비트 블록 (모자란 칸은 0)
        let mut block = 0u64;
        for i in 0..IDS_PER_BLOCK {
            block = (block << 16) | chunk.get(i).copied().unwrap_or(0) as u64;
        }

        // 48비트 → 6비트 8개 (상위 비트부터: 42, 36, ..., 0)
        for i in (0..CHARS_PER_BLOCK).rev() {
            let bits = (block >> (i * 6)) & 0b11_1111;
            result.push(B64[bits as usize] as char);
        }
    }

    let pad = (IDS_PER_BLOCK - deck.len() % IDS_PER_BLOCK) % IDS_PER_BLOCK;
    for _ in 0..pad {
        result.push('=');
    }

    result
}

pub fn decoding_deck_code(code: &str) -> Result<Vec<DefId>, DeckCodeError> {
    let body = code.trim_end_matches('=');
    let pad = code.len() - body.len();

    if pad >= IDS_PER_BLOCK || body.len() % CHARS_PER_BLOCK != 0 || (pad > 0 && body.is_empty()) {
        return Err(DeckCodeError::InvalidLength);
    }

    let mut result = Vec::with_capacity(body.len() / CHARS_PER_BLOCK * IDS_PER_BLOCK);

    for chunk in body.as_bytes().chunks(CHARS_PER_BLOCK) {
        // 글자 8개 → 48비트 블록
        let mut block = 0u64;
        for &c in chunk {
            block = (block << 6) | sextet(c)? as u64;
        }

        // 48비트 → DefId 3개 (상위 16비트부터)
        for i in (0..IDS_PER_BLOCK).rev() {
            result.push(((block >> (i * 16)) & 0xFFFF) as DefId);
        }
    }

    // '='로 표시된 빈 칸은 0이어야 한다
    let real_len = result.len() - pad;
    if result[real_len..].iter().any(|&id| id != 0) {
        return Err(DeckCodeError::InvalidPadding);
    }
    result.truncate(real_len);

    Ok(result)
}

/// Base64 글자 하나 → 6비트 값
fn sextet(c: u8) -> Result<u8, DeckCodeError> {
    match c {
        b'A'..=b'Z' => Ok(c - b'A'),
        b'a'..=b'z' => Ok(c - b'a' + 26),
        b'0'..=b'9' => Ok(c - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(DeckCodeError::InvalidChar(c as char)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_lengths() {
        // 길이 0~7: 빈 칸 0개, 1개, 2개인 경우를 모두 지난다
        let ids: Vec<DefId> = vec![0, 1, 0xFFFF, 42, 0x8000, 7, 12345];
        for len in 0..=ids.len() {
            let deck = &ids[..len];
            let code = encoding_deck_code(deck);
            assert_eq!(decoding_deck_code(&code), Ok(deck.to_vec()), "len={len}, code={code}");
        }
    }

    #[test]
    fn preserves_order() {
        let deck = [3, 1, 2];
        assert_eq!(decoding_deck_code(&encoding_deck_code(&deck)).unwrap(), deck);
    }

    #[test]
    fn known_value() {
        // 1, 2, 3 → 0x0001_0002_0003
        assert_eq!(encoding_deck_code(&[1, 2, 3]), "AAEAAgAD");
        assert_eq!(encoding_deck_code(&[1]), "AAEAAAAA==");
    }

    #[test]
    fn deck_round_trip() {
        let deck = Deck::new(500, vec![1, 2, 3, 0, 7]);
        assert_eq!(Deck::from_code(&deck.to_code()), Ok(deck));

        // 마법사만 있는 덱
        let only_wizard = Deck::new(9, vec![]);
        assert_eq!(Deck::from_code(&only_wizard.to_code()), Ok(only_wizard));
    }

    #[test]
    fn deck_needs_wizard() {
        assert_eq!(Deck::from_code(""), Err(DeckCodeError::MissingWizard));
    }

    #[test]
    fn rejects_bad_codes() {
        assert_eq!(decoding_deck_code("AAEAAgA"), Err(DeckCodeError::InvalidLength));
        assert_eq!(decoding_deck_code("AAEAAgAD==="), Err(DeckCodeError::InvalidLength));
        assert_eq!(decoding_deck_code("=="), Err(DeckCodeError::InvalidLength));
        assert_eq!(decoding_deck_code("AAEAAg!D"), Err(DeckCodeError::InvalidChar('!')));
        // 빈 칸 표시('=')가 있는데 마지막 칸이 0이 아님
        assert_eq!(decoding_deck_code("AAEAAgAD="), Err(DeckCodeError::InvalidPadding));
    }
}
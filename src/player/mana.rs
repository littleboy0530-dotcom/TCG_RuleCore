use crate::card::CardId;

/// 마법사 카드에 max_resources가 없을 때의 자원존 상한
pub const DEFAULT_MAX_MANA: u8 = 10;

/// 자원존. 깐 순서(영창 패턴)는 contents의 순서다.
pub struct Mana{
    contents: Vec<CardId>,
    max_size: u8,
}

impl Mana {
    pub fn new(max_mana: u8) -> Self {
        Mana { contents: vec![], max_size: max_mana }
    }

    pub fn cards(&self) -> &[CardId] {
        &self.contents
    }

    pub fn contains(&self, id: CardId) -> bool {
        self.contents.contains(&id)
    }

    pub fn size(&self) -> usize {
        self.contents.len()
    }

    pub fn max_size(&self) -> u8 {
        self.max_size
    }

    /// 목록만 고친다. 게임 중 이동은 GameState::move_card를 거칠 것.
    pub(crate) fn push(&mut self, id: CardId) {
        self.contents.push(id);
    }

    /// 목록에서 뺀다. 없었으면 false.
    pub(crate) fn remove(&mut self, id: CardId) -> bool {
        super::remove_id(&mut self.contents, id)
    }
}

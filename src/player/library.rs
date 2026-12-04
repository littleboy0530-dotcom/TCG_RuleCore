use crate::{card::CardId, player::{MAX_LIBRARY_SIZE, zone::Zone}};

/// 라이브러리 = 게임 중의 덱 더미 (CardId).
/// 덱 목록(Deck, DefId)으로 게임 시작 시 만들고, 뽑으면 줄어든다.
/// contents의 마지막 원소가 맨 위 카드다.
pub struct Library {
    contents: Vec<CardId>,
}

impl Library {
    /// 이미 섞인 카드들로 만든다. 마지막 원소가 맨 위.
    pub fn new(contents: Vec<CardId>) -> Self {
        Library { contents }
    }

    /// 맨 위 카드 (보기만 한다). 비어 있으면 None.
    /// 실제로 뽑는 것은 GameState의 draw → move_card(id, Hand)가 한다.
    pub fn top(&self) -> Option<CardId> {
        self.contents.last().copied()
    }
}

impl Zone for Library {
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }

    fn capacity(&self) -> Option<usize>{
        Some(MAX_LIBRARY_SIZE)
    }
}
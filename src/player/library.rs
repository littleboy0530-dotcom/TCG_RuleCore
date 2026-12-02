use crate::card::CardId;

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

    /// 맨 위 카드를 뽑는다. 비어 있으면 None.
    pub fn draw(&mut self) -> Option<CardId> {
        self.contents.pop()
    }

    /// 아래에서 위 순서의 카드들.
    pub fn cards(&self) -> &[CardId] {
        &self.contents
    }

    pub fn size(&self) -> usize {
        self.contents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }
}

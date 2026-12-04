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

    /// 맨 위 카드 (보기만 한다). 비어 있으면 None.
    /// 실제로 뽑는 것은 GameState의 draw → move_card(id, Hand)가 한다.
    pub fn top(&self) -> Option<CardId> {
        self.contents.last().copied()
    }

    /// 아래에서 위 순서의 카드들.
    pub fn cards(&self) -> &[CardId] {
        &self.contents
    }

    pub fn contains(&self, id: CardId) -> bool {
        self.contents.contains(&id)
    }

    pub fn size(&self) -> usize {
        self.contents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    /// 맨 위에 올린다. 게임 중 이동은 GameState::move_card를 거칠 것.
    pub(crate) fn push(&mut self, id: CardId) {
        self.contents.push(id);
    }

    /// 목록에서 뺀다. 없었으면 false.
    pub(crate) fn remove(&mut self, id: CardId) -> bool {
        super::remove_id(&mut self.contents, id)
    }
}

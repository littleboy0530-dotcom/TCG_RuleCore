use crate::card::CardId;

pub struct Hand{
    contents: Vec<CardId>,
}

impl Hand {
    pub fn new() -> Self{
        Hand{contents: Vec::with_capacity(super::MAX_HAND_SIZE)}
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

    /// 목록만 고친다. 게임 중 이동은 GameState::move_card를 거칠 것.
    pub(crate) fn push(&mut self, id: CardId) {
        self.contents.push(id);
    }

    /// 목록에서 뺀다. 없었으면 false.
    pub(crate) fn remove(&mut self, id: CardId) -> bool {
        super::remove_id(&mut self.contents, id)
    }
}

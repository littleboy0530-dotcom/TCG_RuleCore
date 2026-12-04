use crate::card::CardId;
use crate::player::zone::Zone;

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
}

impl Zone for Mana{
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }

    fn capacity(&self) -> Option<usize>{
        Some(self.max_size as usize)
    }
}

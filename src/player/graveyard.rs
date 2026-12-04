use crate::card::CardId;
use crate::player::MAX_GRAVEYARD_SIZE;
use crate::player::zone::Zone;

pub struct Graveyard{
    contents: Vec<CardId>,
}

impl Graveyard {
    pub fn new() -> Self {
        Graveyard { contents: vec![] }
    }
}

impl Zone for Graveyard{
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }

    fn capacity(&self) -> Option<usize>{
        Some(MAX_GRAVEYARD_SIZE)
    }
}

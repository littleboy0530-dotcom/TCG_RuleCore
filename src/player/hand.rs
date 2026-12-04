use crate::{card::CardId, player::MAX_HAND_SIZE};
use crate::player::zone::Zone;

pub struct Hand{
    contents: Vec<CardId>,
}

impl Hand {
    pub fn new() -> Self{
        Hand{contents: Vec::with_capacity(MAX_HAND_SIZE)}
    }
}

impl Zone for Hand{
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }

    fn capacity(&self) -> Option<usize>{
        Some(MAX_HAND_SIZE)
    }
}

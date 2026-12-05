use crate::{card::CardId, player::Zone};

pub struct Oblivion{
    contents: Vec<CardId>
}

impl Oblivion{
    pub fn new() -> Self{
        Oblivion{contents: vec![]}
    }
}

impl Zone for Oblivion{
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }
}
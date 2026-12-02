use crate::card::CardId;

pub struct Mana{
    contents: Vec<CardId>,
}

impl Mana {
    pub fn new() -> Self {
        Mana { contents: vec![] }
    }
}
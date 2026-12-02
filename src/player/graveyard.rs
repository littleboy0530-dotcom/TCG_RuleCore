use crate::card::CardId;

pub struct Graveyard{
    contents:Vec<CardId>
}

impl Graveyard {
    pub fn new() -> Self {
        Graveyard { contents: vec![] }
    }
}
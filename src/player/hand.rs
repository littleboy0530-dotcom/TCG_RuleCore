use crate::card::CardId;

pub struct Hand{
    contents: Vec<CardId>,
}

impl Hand {
    pub fn new() -> Self{
        Hand{contents: Vec::with_capacity(10)}
    }
}
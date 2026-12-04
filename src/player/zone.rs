use crate::card::CardId;

pub (crate) trait Zone {
    //직접 구현 메서드들
    fn cards(&self) -> &[CardId];

    fn cards_mut(&mut self) -> &mut Vec<CardId>;

    //end

    fn capacity(&self) -> Option<usize>{
        None
    }

    fn contains(&self, id: CardId) -> bool{
        self.cards().contains(&id)
    }

    fn size(&self) -> usize{ self.cards().len() }

    fn is_empty(&self) -> bool{ self.cards().is_empty() }

    fn is_full(&self) -> bool{
        self.capacity().is_some_and(|max| self.size() >= max)
    }

    fn push(&mut self, id: CardId){
        self.cards_mut().push(id);
    }

    fn remove(&mut self, id: CardId) -> bool{
        let cards = self.cards_mut();
        match cards.iter().position(|&c| c == id) {
            Some(pos) => {
                cards.remove(pos);
                true
            },
            None => false
        }
    }
}
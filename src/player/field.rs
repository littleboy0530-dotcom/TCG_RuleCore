use crate::card::CardId;
use crate::player::MAX_FIELD_SIZE;
use crate::player::zone::Zone;

/// 필드 = 전투 구역. 마법사(hero)도 필드에 있는 것으로 본다.
/// 그래서 `place: Field` 필터는 hero와 contents를 모두 훑는다.
pub struct Field {
    hero: CardId,         //전투 중인 마법사 (def = Deck.wizard), 필드에 항상 1장, 옮길 수 없음
    contents: Vec<CardId>,//소환수 등 나머지 카드
    tool: Option<CardId>,
}

impl Field {
    pub fn new(hero: CardId) -> Field {
        Field { hero, contents: vec![], tool: None }
    }

    pub fn hero(&self) -> CardId {
        self.hero
    }

    /// 필드 위의 모든 카드: hero가 먼저, 그다음 장착한 도구, 그다음 contents 순서.
    pub fn all(&self) -> impl Iterator<Item = CardId> + '_ {
        std::iter::once(self.hero).chain(self.tool).chain(self.contents.iter().copied())
    }

    pub fn tool(&self) -> Option<CardId> {
        self.tool
    }

    ///부르는 쪽에서 장착하려는 카드가 도구가 맞는지 확인해야만 한다.
    ///장착할 카드는 원래 있던 구역에서 먼저 빼야 한다(두 구역에 동시에 있으면 안 됨).
    ///이미 장착한 도구가 있었다면 그 도구의 아이디를 돌려준다. 그 도구를 어디로 보낼지는 부르는 쪽이 정한다.
    pub fn equip(&mut self, id: CardId) -> Option<CardId>{
        self.tool.replace(id)
    }

    ///해제된 도구의 아이디를 돌려준다. 장착한 도구가 없으면 None.
    pub fn unequip(&mut self) -> Option<CardId>{
        self.tool.take()
    }
}

impl Zone for Field{
    /// 마법사와 도구를 뺀 카드들. size, is_empty, 필드 칸 수 계산에 쓴다(마법사와 도구는 칸을 차지하지 않음).
    /// "필드의 모든 카드"(필터, 대상 선택)는 마법사와 도구가 빠지므로 Field::all()을 쓸 것.
    fn cards(&self) -> &[CardId]{
        &self.contents
    }

    fn cards_mut(&mut self) -> &mut Vec<CardId>{
        &mut self.contents
    }

    fn capacity(&self) -> Option<usize>{
        Some(MAX_FIELD_SIZE)
    }

    fn contains(&self, id: CardId) -> bool {
        self.hero == id || self.tool == Some(id) || self.contents.contains(&id)
    }

    /// 장착한 도구도 뺄 수 있다(도구가 파괴되어 묘지로 갈 때). 마법사는 빼지 않는다.
    fn remove(&mut self, id: CardId) -> bool {
        if self.tool == Some(id) {
            self.tool = None;
            return true;
        }
        match self.contents.iter().position(|&c| c == id) {
            Some(pos) => { self.contents.remove(pos); true }
            None => false,
        }
    }
}

use crate::card::CardId;
use crate::player::MAX_FIELD_SIZE;
use crate::player::zone::Zone;

/// 필드 = 전투 구역. 마법사(hero)도 필드에 있는 것으로 본다.
/// 그래서 `place: Field` 필터는 hero와 contents를 모두 훑는다.
pub struct Field {
    hero: CardId,         //전투 중인 마법사 (def = Deck.wizard), 필드에 항상 1장, 옮길 수 없음
    contents: Vec<CardId>,//소환수, 도구 등 나머지 카드
}

impl Field {
    pub fn new(hero: CardId) -> Field {
        Field { hero, contents: vec![] }
    }

    pub fn hero(&self) -> CardId {
        self.hero
    }

    /// 필드 위의 모든 카드: hero가 먼저, 그다음 contents 순서.
    pub fn all(&self) -> impl Iterator<Item = CardId> + '_ {
        std::iter::once(self.hero).chain(self.contents.iter().copied())
    }
}

impl Zone for Field{
    /// 마법사를 뺀 카드들. size, is_empty, 필드 칸 수 계산에 쓴다.
    /// "필드의 모든 카드"(필터, 대상 선택)는 마법사가 빠지므로 Field::all()을 쓸 것.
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
        self.hero == id || self.contents.contains(&id)
    }
}

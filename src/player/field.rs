use crate::card::CardId;

/// 필드 = 전투 구역. 마법사(hero)도 필드에 있는 것으로 본다.
/// 그래서 `place: Field` 필터는 hero와 contents를 모두 훑는다.
pub struct Field {
    hero: CardId,         //전투 중인 마법사 (def = Deck.wizard), 필드에 항상 1장
    contents: Vec<CardId>,//소환수, 도구 등 나머지 카드
}

impl Field {
    pub fn new(hero: CardId) -> Field {
        Field { hero, contents: vec![] }
    }

    pub fn hero(&self) -> &CardId {
        &self.hero
    }

    /// 필드 위의 모든 카드: hero가 먼저, 그다음 contents 순서.
    pub fn all(&self) -> impl Iterator<Item = &CardId> {
        std::iter::once(&self.hero).chain(self.contents.iter())
    }
}

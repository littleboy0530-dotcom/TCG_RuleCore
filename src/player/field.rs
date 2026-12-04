use crate::card::CardId;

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

    /// 마법사를 뺀 카드들 (소환수, 도구)
    pub fn cards(&self) -> &[CardId] {
        &self.contents
    }

    /// 필드 위의 모든 카드: hero가 먼저, 그다음 contents 순서.
    pub fn all(&self) -> impl Iterator<Item = CardId> + '_ {
        std::iter::once(self.hero).chain(self.contents.iter().copied())
    }

    /// 마법사 포함
    pub fn contains(&self, id: CardId) -> bool {
        self.hero == id || self.contents.contains(&id)
    }

    /// 마법사를 뺀 카드 수 (필드 칸 수)
    pub fn size(&self) -> usize {
        self.contents.len()
    }

    /// 목록만 고친다. 게임 중 이동은 GameState::move_card를 거칠 것.
    pub(crate) fn push(&mut self, id: CardId) {
        self.contents.push(id);
    }

    /// contents에서 뺀다. 마법사나 없는 카드면 false.
    pub(crate) fn remove(&mut self, id: CardId) -> bool {
        super::remove_id(&mut self.contents, id)
    }
}

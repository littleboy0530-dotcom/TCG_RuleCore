use serde::{Deserialize, Serialize};
pub mod deck;
pub mod graveyard;
pub mod hand;
pub mod wizard;
pub mod mana;
pub mod field;
pub mod library;

pub use wizard::*;
pub use deck::*;
pub use hand::*;
pub use mana::*;
pub use graveyard::*;
pub use field::*;
pub use library::*;

use crate::card::CardId;

pub type PlayerId = u16;

/// 플레이어 = 좌석. 구역들을 갖고 턴을 진행한다.
/// 싸우는 마법사(hero)는 카드처럼 동작하며 field 안에 있다.
pub struct Player{
    id: PlayerId,
    field: Field,//hero 포함
    library: Library,//덱 더미 (덱 목록 Deck은 게임 시작 때만 쓴다)
    hand: Hand,
    mana: Mana,
    graveyard: Graveyard,
}

impl Player {
    pub fn new(id: PlayerId, hero: CardId, library: Library) -> Self {
        Player { id, field: Field::new(hero),
                 library, hand: Hand::new(),
                 mana: Mana::new(),
                 graveyard: Graveyard::new() }
    }

    pub fn id(&self) -> PlayerId {
        self.id
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    pub fn library(&self) -> &Library {
        &self.library
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PlayerRef{
    Me,
    Opponent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Place{
    Field,
    Library,//덱 더미
    Hand,
    Mana,
    Graveyard,
}
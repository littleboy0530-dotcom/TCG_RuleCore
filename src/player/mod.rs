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

const MAX_FIELD_SIZE:usize = 5;//마법사 제외
const MAX_HAND_SIZE:usize = 10;
const MAX_LIBRARY_SIZE:usize = 128;
const MAX_GRAVEYARD_SIZE:usize = 512;

/// 구역 목록에서 id 하나를 순서를 유지하며 뺀다. 없었으면 false.
fn remove_id(list: &mut Vec<CardId>, id: CardId) -> bool {
    match list.iter().position(|&c| c == id) {
        Some(i) => { list.remove(i); true }
        None => false,
    }
}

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
    pub fn new(id: PlayerId, hero: CardId, library: Library, max_mana: u8) -> Self {
        Player { id, field: Field::new(hero),
                 library, hand: Hand::new(),
                 mana: Mana::new(max_mana),
                 graveyard: Graveyard::new() }
    }

    /// 구역이 가득 차서 더 넣을 수 없는지
    pub fn is_full(&self, place: Place) -> bool {
        match place {
            Place::Field => self.field.size() >= MAX_FIELD_SIZE,
            Place::Graveyard => self.graveyard.size() >= MAX_GRAVEYARD_SIZE,
            Place::Hand => self.hand.size() >= MAX_HAND_SIZE,
            Place::Mana => self.mana.size() >= self.mana.max_size() as usize,
            Place::Library => self.library.size() >= MAX_LIBRARY_SIZE,
        }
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

    pub fn hand(&self) -> &Hand {
        &self.hand
    }

    pub fn graveyard(&self) -> &Graveyard {
        &self.graveyard
    }

    pub fn mana(&self) -> &Mana {
        &self.mana
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PlayerRef{
    Me,
    Opponent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place{
    Field,
    Library,//덱 더미
    Hand,
    Mana,
    Graveyard,
}
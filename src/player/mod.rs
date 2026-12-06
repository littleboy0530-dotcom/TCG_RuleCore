use serde::{Deserialize, Serialize};
pub mod deck;
pub mod graveyard;
pub mod hand;
pub mod wizard;
pub mod mana;
pub mod field;
pub mod library;
pub mod zone;
pub mod oblivion;

pub use wizard::*;
pub use deck::*;
pub use hand::*;
pub use mana::*;
pub use graveyard::*;
pub use field::*;
pub use library::*;
pub use oblivion::*;
pub(crate) use zone::Zone;

use crate::card::CardId;

pub type PlayerId = u16;

const MAX_FIELD_SIZE:usize = 5;//마법사 제외
const MAX_HAND_SIZE:usize = 10;
const MAX_LIBRARY_SIZE:usize = 128;
const MAX_GRAVEYARD_SIZE:usize = 512;

/// 플레이어 = 좌석. 구역들을 갖고 턴을 진행한다.
/// 싸우는 마법사(hero)는 카드처럼 동작하며 field 안에 있다.
pub struct Player{
    id: PlayerId,
    pub(crate) mulligan: bool,//멀리건을 마쳤는지 (1회)
    field: Field,//hero 포함
    library: Library,//덱 더미 (덱 목록 Deck은 게임 시작 때만 쓴다)
    hand: Hand,
    mana: Mana,
    graveyard: Graveyard,
    oblivion: Oblivion,
}

impl Player {
    pub fn new(id: PlayerId, hero: CardId, library: Library, max_mana: u8) -> Self {
        Player { id, mulligan: false,
                 field: Field::new(hero),
                 library, hand: Hand::new(),
                 mana: Mana::new(max_mana),
                 graveyard: Graveyard::new(),
                 oblivion: Oblivion::new(),
                }
    }

    /// 구역이 가득 차서 더 넣을 수 없는지
    pub fn is_full(&self, place: Place) -> bool {
        self.zone(place).is_full()
    }

    pub fn id(&self) -> PlayerId {
        self.id
    }

    pub fn hand(&self) -> &Hand{
        &self.hand
    }

    pub fn mana_mut(&mut self) -> &mut Mana{
        &mut self.mana
    }

    /// 카드를 넣고 빼는 것은 move_card로 할 것 (불변식 유지)
    pub(crate) fn hand_mut(&mut self) -> &mut Hand{
        &mut self.hand
    }

    pub fn field(&self) -> &Field{
        &self.field
    }

    pub(crate) fn field_mut(&mut self) -> &mut Field{
        &mut self.field
    }

    /// 덱 더미. top()으로 맨 위 카드를 볼 때 쓴다.
    pub fn library(&self) -> &Library{
        &self.library
    }

    pub(crate) fn library_mut(&mut self) -> &mut Library{
        &mut self.library
    }

    pub (crate) fn zone(&self, place: Place) -> &dyn Zone {
        match place {
            Place::Field => &self.field,
            Place::Hand => &self.hand,
            Place::Mana => &self.mana,
            Place::Graveyard => &self.graveyard,
            Place::Library => &self.library,
            Place::Oblivion => &self.oblivion,
        }
    }

    pub(crate) fn zone_mut(&mut self, place: Place) -> &mut dyn Zone {
        match place {
            Place::Field => &mut self.field,
            Place::Hand => &mut self.hand,
            Place::Mana => &mut self.mana,
            Place::Graveyard => &mut self.graveyard,
            Place::Library => &mut self.library,
            Place::Oblivion => &mut self.oblivion,
        }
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
    Oblivion,
}

impl Place {
    pub (crate) fn list() -> [Place;6]{
        [Place::Field, Place::Graveyard, Place::Hand, Place::Library, Place::Mana, Place::Oblivion]
    }
}
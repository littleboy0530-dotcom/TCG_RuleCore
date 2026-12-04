use std::{collections::HashMap, rc::Rc};

use crate::card::{CardDb, CardId, CardInstance, DefId};
use crate::player::{DEFAULT_MAX_MANA, Deck, Library, Place, Player, PlayerId};

pub struct GameState {
    db: Rc<CardDb>,
    next_id: CardId,
    cards: HashMap<CardId, CardInstance>,
    players: [Player;2],
    active_player:PlayerId,
    turn: u32,
    rng: Rng,
}

/// 게임을 시작하지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum SetupError {
    UnknownCard(DefId), // CardDb에 없는 카드
    NotWizard(DefId),   // Deck.wizard가 마법사 카드가 아님
}

impl GameState {
    /// 덱 목록(DefId)으로 게임을 만든다.
    /// 마법사는 필드의 hero가 되고, contents는 CardInstance로 만들어 섞은 뒤 library가 된다.
    pub fn new(db: CardDb, decks: [Deck; 2], seed: u64) -> Result<Self, SetupError> {
        let db = Rc::new(db);
        let mut rng = Rng::new(seed);
        let mut cards = HashMap::new();
        let mut next_id: CardId = 0;

        let [d0, d1] = decks;
        let p0 = setup_player(0, &d0, &db, &mut cards, &mut next_id, &mut rng)?;
        let p1 = setup_player(1, &d1, &db, &mut cards, &mut next_id, &mut rng)?;

        Ok(GameState { db, next_id, cards,
                       players: [p0, p1],
                       active_player: 0, turn: 0,
                       rng })
    }

    pub fn move_card(&mut self, id: CardId, to: Place) -> Result<(), MoveError> {
        if id >= self.next_id{
            return Err(MoveError::UnreleasedCardId)
        }
        
        let (player_id, place) = match self.find_card(id) {
            Some(location_info) => location_info,
            None => return Err(MoveError::CardNotExist(id))
        };

        // 마법사는 게임 내내 Field.hero 자리에 고정
        if self.players[player_id as usize].field().hero() == id {
            return Err(MoveError::CannotMoveHero(id));
        }



        Ok(())
    }

    /// 카드가 있는 곳: (구역의 주인, 구역). 게임에 없는 카드면 None.
    /// 마법사(hero)는 Place::Field로 찾힌다.
    pub fn find_card(&self, id: CardId) -> Option<(PlayerId, Place)> {
        for player in &self.players {
            let place = if player.field().contains(id) {
                Place::Field
            } else if player.hand().contains(id) {
                Place::Hand
            } else if player.mana().contains(id) {
                Place::Mana
            } else if player.graveyard().contains(id) {
                Place::Graveyard
            } else if player.library().contains(id) {
                Place::Library
            } else {
                continue;
            };
            return Some((player.id(), place));
        }
        None
    }
}

/// 카드 한 장을 만들어 저장소에 넣고 새 CardId를 돌려준다.
fn spawn(def_id: DefId, owner: PlayerId, db: &CardDb,
         cards: &mut HashMap<CardId, CardInstance>, next_id: &mut CardId) -> Result<CardId, SetupError> {
    let def = db.get(def_id).ok_or(SetupError::UnknownCard(def_id))?;
    let id = *next_id;
    *next_id += 1;
    cards.insert(id, CardInstance::new(id, def, owner));
    Ok(id)
}

fn setup_player(id: PlayerId, deck: &Deck, db: &CardDb,
                cards: &mut HashMap<CardId, CardInstance>, next_id: &mut CardId,
                rng: &mut Rng) -> Result<Player, SetupError> {
    let wizard = db.get(deck.wizard).ok_or(SetupError::UnknownCard(deck.wizard))?;
    let Some(wizard_def) = wizard.as_wizard() else {
        return Err(SetupError::NotWizard(deck.wizard));
    };
    let max_mana = wizard_def.max_resources.unwrap_or(DEFAULT_MAX_MANA);
    let hero = spawn(deck.wizard, id, db, cards, next_id)?;

    let mut library = Vec::with_capacity(deck.contents.len());
    for &def_id in &deck.contents {
        library.push(spawn(def_id, id, db, cards, next_id)?);
    }
    rng.shuffle(&mut library);

    Ok(Player::new(id, hero, Library::new(library), max_mana))
}

/// 카드를 옮기지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum MoveError{
    UnreleasedCardId,       // 아직 발급되지 않은 CardId
    CardNotExist(CardId),   // 발급됐지만 어느 구역에도 없음
    CannotMoveHero(CardId), // 마법사는 필드에 고정
}

struct Rng {
    seed:u64,
}

impl Rng {
    fn new(seed: u64) -> Self{
        if seed == 0 {
            return Rng { seed: 0x_A323BC2E }
        }
        Rng { seed }
    }

    fn next(&mut self) -> u64 {
        let mut x = self.seed;
        
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;

        x
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn choose<'a, T>(&mut self, slice: &'a[T]) -> Option<&'a T> {
        if slice.is_empty() {return None}

        let idx = self.below(slice.len() as u64) as usize;
        slice.get(idx)
    }

    fn choose_mut<'a, T>(&mut self, slice: &'a mut [T]) -> Option<&'a mut T> {
        if slice.is_empty() {return None}

        let idx = self.below(slice.len() as u64) as usize;
        slice.get_mut(idx)
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        if slice.len() <= 1 {
            return;
        }

        for i in (1..slice.len()).rev() {
            let j = self.below((i + 1) as u64) as usize;
            slice.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn db() -> CardDb {
        CardDb::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/card_db")).unwrap()
    }

    fn deck() -> Deck {
        Deck::new(1, vec![101, 101, 102, 301, 901])
    }

    fn library_defs(game: &GameState, p: usize) -> Vec<DefId> {
        game.players[p].library().cards().iter().map(|id| game.cards[id].def.id).collect()
    }

    #[test]
    fn hero_is_on_field_and_library_is_full() {
        let game = GameState::new(db(), [deck(), deck()], 42).unwrap();
        // 플레이어당 마법사 1장 + contents 5장
        assert_eq!(game.cards.len(), 12);
        for (i, p) in game.players.iter().enumerate() {
            assert_eq!(p.id() as usize, i);
            let hero = &game.cards[&p.field().hero()];
            assert!(hero.is_wizard());
            assert_eq!(hero.owner, p.id());
            assert_eq!(p.library().size(), 5);
            assert!(p.library().cards().iter().all(|id| game.cards[id].owner == p.id()));
        }
        let mut defs = library_defs(&game, 0);
        defs.sort();
        assert_eq!(defs, vec![101, 101, 102, 301, 901]);
    }

    #[test]
    fn same_seed_same_shuffle() {
        let a = GameState::new(db(), [deck(), deck()], 7).unwrap();
        let b = GameState::new(db(), [deck(), deck()], 7).unwrap();
        assert_eq!(library_defs(&a, 0), library_defs(&b, 0));
        assert_eq!(library_defs(&a, 1), library_defs(&b, 1));
    }

    #[test]
    fn rejects_bad_decks() {
        let unknown = Deck::new(1, vec![101, 9999]);
        assert_eq!(GameState::new(db(), [deck(), unknown], 1).err(), Some(SetupError::UnknownCard(9999)));
        let no_wizard = Deck::new(101, vec![]);
        assert_eq!(GameState::new(db(), [no_wizard, deck()], 1).err(), Some(SetupError::NotWizard(101)));
    }

    #[test]
    fn find_card_finds_every_card_once() {
        let game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        for (&id, card) in &game.cards {
            let (player, place) = game.find_card(id).expect("모든 카드는 어딘가에 있어야 함");
            assert_eq!(player, card.owner);
            if card.is_wizard() {
                assert!(matches!(place, Place::Field)); // 마법사도 필드
            } else {
                assert!(matches!(place, Place::Library));
            }
        }
        assert_eq!(game.find_card(game.next_id), None);
    }

    #[test]
    fn hero_cannot_move() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let hero = game.players[0].field().hero();
        assert_eq!(game.move_card(hero, Place::Hand), Err(MoveError::CannotMoveHero(hero)));
        assert_eq!(game.move_card(game.next_id, Place::Hand), Err(MoveError::UnreleasedCardId));
    }

    #[test]
    fn is_full_means_no_room() {
        let game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let p = &game.players[0];
        // 빈 구역은 가득 차지 않았다
        assert!(!p.is_full(Place::Field));
        assert!(!p.is_full(Place::Hand));
        assert!(!p.is_full(Place::Mana)); // 적색 마법사: 상한 5, 0장
    }

    #[test]
    fn zero_max_mana_is_full_without_panic() {
        let p = Player::new(0, 0, Library::new(vec![]), 0);
        assert!(p.is_full(Place::Mana));
    }
}

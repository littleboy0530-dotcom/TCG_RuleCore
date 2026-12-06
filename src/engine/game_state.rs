use std::{collections::{HashMap, VecDeque}, rc::Rc};

use crate::card::{CardDb, CardId, CardInstance, DefId};
use crate::player::{DEFAULT_MAX_MANA, Deck, Library, Place, Player, PlayerId};
use crate::engine::{action::{Action, ActionError}, effect::PendingTrigger, event::Event};

pub struct GameState {
    db: Rc<CardDb>,
    phase: Phase,
    next_id: CardId,
    cards: HashMap<CardId, CardInstance>,
    players: [Player;2],
    first_player: PlayerId,
    pub(crate) active_player:PlayerId,
    pub(crate) turn: u32,//선공의 첫 턴이 1. 양쪽 턴을 합쳐 센다
    pub(crate) can_place_resource: bool,//이번 턴에 아직 자원을 깔 수 있는지 (깔거나 카드를 쓰면 닫힘)
    events: Vec<Event>,
    pub(crate) triggers: VecDeque<PendingTrigger>,//처리를 기다리는 트리거 (파괴시 등)
    result: Option<GameResult>,
    rng: Rng,
}

/// 게임을 시작하지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum SetupError {
    UnknownCard(DefId), // CardDb에 없는 카드
    NotWizard(DefId),   // Deck.wizard가 마법사 카드가 아님
    UnmatchedDeckSize{wizard_deck_size: usize, deck_size: usize},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameResult{
    Win(PlayerId),
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase{
    Setup,
    Mulligan,               // 양쪽의 멀리건을 기다림
    Main(PlayerId),         // 그 플레이어의 턴
    // 나중에: Pending(Decision) (상대에게 묻는 선택: 전조 발동 여부 등)
    GameOver(GameResult),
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
        let first = rng.below(2) as PlayerId;

        Ok(GameState { db, phase:Phase::Setup,
                       next_id, cards,
                       players: [p0, p1],
                       first_player: first,
                       active_player: first, 
                       turn: 0, can_place_resource: false,
                       events: Vec::new(), triggers: VecDeque::new(),
                       result: None,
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

        // 도착 구역은 항상 카드 주인의 것 (예: 상대가 조종하던 내 카드는 내 묘지로)
        let owner = self.cards[&id].owner;
        let same_zone = owner == player_id && place == to;
        if !same_zone && self.players[owner as usize].is_full(to) {
            return Err(MoveError::ZoneFull(to));
        }

        self.players[player_id as usize].zone_mut(place).remove(id);
        self.players[owner as usize].zone_mut(to).push(id);

        Ok(())
    }

    pub (crate) fn emit(&mut self, event: Event){
        self.events.push(event);
    }

    pub fn take_events(&mut self) -> Vec<Event>{
        std::mem::take(&mut self.events)
    }

    pub fn start(&mut self) -> Vec<Event>{
        if self.phase != Phase::Setup{
            return vec![]
        }
        
        self.deal_opening_hand();

        self.set_phase(Phase::Mulligan);
        self.take_events()
    }

    /// 플레이어의 입력 하나를 처리하고, 그 결과로 일어난 일을 순서대로 돌려준다.
    /// 거부된 입력(Err)은 게임 상태를 바꾸지 않는다.
    pub fn apply(&mut self, player: PlayerId, action: Action) -> Result<Vec<Event>, ActionError>{
        self.events.clear();
        self.check_phase(player, &action)?;

        let result = match action {
            Action::Mulligan { replace } => self.mulligan(player, &replace).map(|_| ()).map_err(ActionError::from),
            Action::PlaceResource(card) => self.place_resource(player, card).map_err(ActionError::from),
            Action::EndTurn => { self.end_turn(); Ok(()) },
            Action::Cast { card, x, pay, targets } =>
                self.cast(player, card, x, pay.as_deref(), &targets).map_err(ActionError::from),
            Action::Attack { attacker, target } =>
                self.attack(player, attacker, target).map_err(ActionError::from),
        };
        self.run_triggers();
        if let Err(e) = result {
            self.events.clear();
            return Err(e);
        }
        self.advance_phase();

        Ok(self.take_events())
    }

    fn check_phase(&self, player: PlayerId, action: &Action) -> Result<(), ActionError>{
        match (self.phase, action) {
            (Phase::GameOver(result), _) => Err(ActionError::GameOver(result)),
            (Phase::Setup, _) => Err(ActionError::UnmatchedPhase),
            (Phase::Mulligan, Action::Mulligan { .. }) => Ok(()), // 양쪽 동시에
            (Phase::Mulligan, _) => Err(ActionError::UnmatchedPhase),
            (Phase::Main(_), Action::Mulligan { .. }) => Err(ActionError::UnmatchedPhase),
            (Phase::Main(active), _) if active != player => Err(ActionError::UnmatchedPlayer),
            (Phase::Main(_), _) => Ok(()),
        }
    }

    /// 입력을 처리한 뒤 다음 단계로 넘어갈 조건이 되었으면 넘긴다.
    fn advance_phase(&mut self){
        match self.phase {
            Phase::Mulligan => {
                if self.players.iter().all(|p| p.mulligan){
                    self.active_player = self.first_player;
                    self.turn = 1;
                    self.set_phase(Phase::Main(self.first_player));
                    self.start_turn();
                }
            },
            _ => {},
        }
    }

    pub(crate) fn set_phase(&mut self, phase: Phase){
        self.phase = phase;
        self.emit(Event::PhaseChanged(phase));
    }

    pub fn annihilate(&mut self, id: CardId) -> Result<(), MoveError>{
        let (player_id, place) = match self.find_card(id) {
            Some(location_info) => location_info,
            None => return Err(MoveError::CardNotExist(id))//이미 영멸된걸로 판단하고 넘어감
        };

        if self.players[player_id as usize].field().hero() == id {
            return Err(MoveError::CannotMoveHero(id));
        }

        self.players[player_id as usize].zone_mut(place).remove(id);
        let _ = self.cards.remove(&id);

        Ok(())
    }

    /// 카드들을 각자 주인의 덱 더미에 넣고 섞는다(멀리건 등).
    /// 넣는 것은 move_card가 하므로 원래 구역에서 빠지고 상한도 검사한다.
    /// rng가 비공개 필드라서 action.rs 같은 다른 모듈에서는 이 함수를 통해 섞는다.
    pub(crate) fn shuffle_into_library(&mut self, cards: &[CardId]) -> Result<(), MoveError> {
        for &card in cards {
            self.move_card(card, Place::Library)?;
        }
        // 카드를 받은 덱 더미만 한 번씩 섞는다
        for player in &mut self.players {
            if cards.iter().any(|&card| self.cards[&card].owner == player.id()) {
                // players와 rng는 서로 다른 필드라 동시에 빌릴 수 있다
                player.library_mut().shuffle(&mut self.rng);
            }
        }
        Ok(())
    }

    pub fn first_player(&self) -> PlayerId { self.first_player }

    pub fn is_first(&self, player: PlayerId) -> bool { player == self.first_player }

    pub fn opponent(player: PlayerId) -> PlayerId { 1 - player }

    /// 게임 결과. 진행 중이면 None.
    pub fn result(&self) -> Option<GameResult> { self.result }

    /// 게임을 끝낸다. 이미 끝났으면 처음 결과를 유지한다.
    pub(crate) fn end_game(&mut self, result: GameResult) {
        if self.result.is_none() {
            self.result = Some(result);
            self.emit(Event::GameEnded(result));
            self.set_phase(Phase::GameOver(result));
        }
    }

    pub fn turn(&self) -> u32 { self.turn }

    pub fn active_player(&self) -> PlayerId { self.active_player }

    pub(crate) fn card(&self, id: CardId) -> Option<&CardInstance> {
        self.cards.get(&id)
    }

    /// 카드가 있는 곳: (구역의 주인, 구역). 게임에 없는 카드면 None.
    /// 마법사(hero)는 Place::Field로 찾힌다.
    pub fn find_card(&self, id: CardId) -> Option<(PlayerId, Place)> {
        for player in &self.players {
            for place in Place::list(){
                if player.zone(place).contains(id){
                    return Some((player.id(), place))
                }
            }
        }
        None
    }

    pub fn phase(&self) -> Phase{
        self.phase
    }

    pub fn players(&self) -> &[Player;2]{
        &self.players
    }

    pub fn players_mut(&mut self) -> &mut [Player;2]{
        &mut self.players
    }

    pub(crate) fn card_mut(&mut self, id: CardId) -> Option<&mut CardInstance> {
        self.cards.get_mut(&id)
    }

    /// 시드 RNG로 하나를 고른다 (무작위 대상 등)
    pub(crate) fn rng_choose<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        self.rng.choose(items).copied()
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

    if wizard_def.deck_size as usize != deck.contents.len(){
            return Err(SetupError::UnmatchedDeckSize 
                { wizard_deck_size: wizard_def.deck_size as usize, deck_size: deck.contents.len() })
    }
    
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
    ZoneFull(Place),        // 도착 구역이 가득 참
}

pub(crate) struct Rng {
    seed:u64,
}

impl Rng {
    fn new(seed: u64) -> Self{
        if seed == 0 {
            return Rng { seed: 0x_A323BC2E }
        }
        Rng { seed }
    }

    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.seed;
        
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;

        x
    }

    ///구간 (0..n)에서 랜덤으로 1개를 뽑는다.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    pub(crate) fn choose<'a, T>(&mut self, slice: &'a[T]) -> Option<&'a T> {
        if slice.is_empty() {return None}

        let idx = self.below(slice.len() as u64) as usize;
        slice.get(idx)
    }

    pub(crate) fn choose_mut<'a, T>(&mut self, slice: &'a mut [T]) -> Option<&'a mut T> {
        if slice.is_empty() {return None}

        let idx = self.below(slice.len() as u64) as usize;
        slice.get_mut(idx)
    }

    pub(crate) fn shuffle<T>(&mut self, slice: &mut [T]) {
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

    /// 적색 마법사(deck_size 30)에 맞춘 30장 덱
    fn deck() -> Deck {
        Deck::new(1, vec![101, 101, 102, 301, 901].repeat(6))
    }

    fn library_defs(game: &GameState, p: usize) -> Vec<DefId> {
        game.players[p].zone(Place::Library).cards().iter().map(|id| game.cards[id].def.id).collect()
    }

    #[test]
    fn hero_is_on_field_and_library_is_full() {
        let game = GameState::new(db(), [deck(), deck()], 42).unwrap();
        // 플레이어당 마법사 1장 + contents 30장
        assert_eq!(game.cards.len(), 62);
        for (i, p) in game.players.iter().enumerate() {
            assert_eq!(p.id() as usize, i);
            let hero = &game.cards[&p.field().hero()];
            assert!(hero.is_wizard());
            assert_eq!(hero.owner, p.id());
            assert_eq!(p.zone(Place::Library).size(), 30);
            assert!(p.zone(Place::Library).cards().iter().all(|id| game.cards[id].owner == p.id()));
        }
        let mut defs = library_defs(&game, 0);
        defs.sort();
        let mut expected = deck().contents;
        expected.sort();
        assert_eq!(defs, expected);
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
        let mut contents = vec![101; 29];
        contents.push(9999);
        let unknown = Deck::new(1, contents);
        assert_eq!(GameState::new(db(), [deck(), unknown], 1).err(), Some(SetupError::UnknownCard(9999)));
        let no_wizard = Deck::new(101, vec![]);
        assert_eq!(GameState::new(db(), [no_wizard, deck()], 1).err(), Some(SetupError::NotWizard(101)));
        let short = Deck::new(1, vec![101; 29]);
        assert_eq!(GameState::new(db(), [deck(), short], 1).err(),
                   Some(SetupError::UnmatchedDeckSize { wizard_deck_size: 30, deck_size: 29 }));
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

    /// 불변식: 모든 카드가 정확히 한 구역에 한 번만 있다.
    fn assert_consistent(game: &GameState) {
        let mut seen: Vec<CardId> = Vec::new();
        for p in &game.players {
            seen.extend(p.field().all());
            // 필드는 마법사 때문에 all()로 따로 센다
            for place in Place::list().into_iter().filter(|&p| p != Place::Field) {
                seen.extend_from_slice(p.zone(place).cards());
            }
        }
        seen.sort();
        let mut all: Vec<CardId> = game.cards.keys().copied().collect();
        all.sort();
        assert_eq!(seen, all, "구역의 카드 목록과 저장소가 어긋남 (중복 또는 누락)");
    }

    #[test]
    fn move_card_moves_without_touching_state() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        {
            let card = game.cards.get_mut(&id).unwrap();
            card.damage = 3;
            card.tapped = true;
            card.controller = 1;
        }

        game.move_card(id, Place::Field).unwrap();
        assert_eq!(game.find_card(id), Some((0, Place::Field)));
        // move_card는 옮기기만 한다. 상태는 그대로
        let card = &game.cards[&id];
        assert_eq!((card.damage, card.tapped, card.controller), (3, true, 1));
        assert_consistent(&game);

        game.move_card(id, Place::Graveyard).unwrap();
        assert_eq!(game.find_card(id), Some((0, Place::Graveyard)));
        assert_consistent(&game);
    }

    #[test]
    fn reset_returns_card_to_new_state() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        let card = game.cards.get_mut(&id).unwrap();
        card.damage = 3;
        card.tapped = true;
        card.controller = 1;
        card.entered_turn = 4;
        card.reset();
        assert_eq!((card.damage, card.tapped, card.controller, card.entered_turn), (0, false, 0, 0));
    }

    #[test]
    fn leaving_card_goes_to_owner_zone() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        // 0번 플레이어의 카드가 1번 플레이어 필드에 있는 상황 (조종권을 빼앗긴 경우)
        let id = game.players[0].library().top().unwrap();
        game.players[0].zone_mut(Place::Library).remove(id);
        game.players[1].zone_mut(Place::Field).push(id);
        assert_eq!(game.find_card(id), Some((1, Place::Field)));

        game.move_card(id, Place::Graveyard).unwrap();
        assert_eq!(game.find_card(id), Some((0, Place::Graveyard)));
        assert_consistent(&game);
    }

    #[test]
    fn full_zone_rejects_and_keeps_card() {
        let many = Deck::new(1, vec![101; 30]);
        let mut game = GameState::new(db(), [many, deck()], 3).unwrap();
        for _ in 0..5 {
            let id = game.players[0].library().top().unwrap();
            game.move_card(id, Place::Field).unwrap();
        }
        let id = game.players[0].library().top().unwrap();
        assert_eq!(game.move_card(id, Place::Field), Err(MoveError::ZoneFull(Place::Field)));
        assert_eq!(game.find_card(id), Some((0, Place::Library)));
        assert_consistent(&game);
    }

    #[test]
    fn move_to_oblivion_keeps_card() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        game.move_card(id, Place::Oblivion).unwrap();
        assert_eq!(game.find_card(id), Some((0, Place::Oblivion)));
        assert!(game.cards.contains_key(&id)); // 망각은 기억한다
        assert_consistent(&game);
    }

    #[test]
    fn annihilate_forgets_card() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        let before = game.cards.len();

        game.annihilate(id).unwrap();
        assert_eq!(game.find_card(id), None);
        assert!(!game.cards.contains_key(&id)); // 엔진도 기억하지 않는다
        assert_eq!(game.cards.len(), before - 1);
        assert_consistent(&game);

        // 다시 영멸하거나 옮기려 하면 없는 카드
        assert_eq!(game.annihilate(id), Err(MoveError::CardNotExist(id)));
        assert_eq!(game.move_card(id, Place::Hand), Err(MoveError::CardNotExist(id)));
    }

    #[test]
    fn annihilate_from_oblivion() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        game.move_card(id, Place::Oblivion).unwrap();
        game.annihilate(id).unwrap();
        assert_eq!(game.find_card(id), None);
        assert_consistent(&game);
    }

    /// 0번 플레이어 덱 맨 위 n장을 손으로 옮기고 그 카드들을 돌려준다
    fn to_hand(game: &mut GameState, n: usize) -> Vec<CardId> {
        (0..n).map(|_| {
            let id = game.players[0].library().top().unwrap();
            game.move_card(id, Place::Hand).unwrap();
            id
        }).collect()
    }

    #[test]
    fn shuffle_into_library_moves_cards_back() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let hand = to_hand(&mut game, 5);
        let back = &hand[..2];

        game.shuffle_into_library(back).unwrap();
        for &id in back {
            assert_eq!(game.find_card(id), Some((0, Place::Library)));
        }
        assert_eq!(game.players[0].zone(Place::Hand).size(), 3);
        assert_eq!(game.players[0].zone(Place::Library).size(), 27);
        assert_consistent(&game);
    }

    #[test]
    fn shuffle_into_library_is_same_for_same_seed() {
        let run = || {
            let mut game = GameState::new(db(), [deck(), deck()], 9).unwrap();
            let hand = to_hand(&mut game, 5);
            game.shuffle_into_library(&hand[..3]).unwrap();
            game.players[0].zone(Place::Library).cards().to_vec()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn shuffle_into_library_rejects_hero() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let hero = game.players[0].field().hero();
        assert_eq!(game.shuffle_into_library(&[hero]), Err(MoveError::CannotMoveHero(hero)));
    }

    #[test]
    fn hero_cannot_be_annihilated() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let hero = game.players[1].field().hero();
        assert_eq!(game.annihilate(hero), Err(MoveError::CannotMoveHero(hero)));
        assert!(game.cards.contains_key(&hero));
    }

    #[test]
    fn new_card_ids_are_not_reused_after_annihilate() {
        let mut game = GameState::new(db(), [deck(), deck()], 3).unwrap();
        let id = game.players[0].library().top().unwrap();
        let next = game.next_id;
        game.annihilate(id).unwrap();
        assert_eq!(game.next_id, next); // 발급 번호는 줄지 않는다
    }
}

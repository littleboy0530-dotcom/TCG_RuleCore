use crate::{card::CardId, engine::game_state::{GameResult, MoveError, Phase}, player::{Place, PlayerId, Zone}};

use super::{event::Event, game_state::GameState};

/// 시작 손패 장수 (양쪽 모두)
pub const OPENING_HAND_SIZE: usize = 5;

/// 뽑은 카드가 간 곳
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawResult {
    Drawn(CardId),  // 손으로 들어감
    Burned(CardId), // 손패가 가득 차서 망각됨 (상대에게도 공개)
}

impl GameState {
    /// 덱 맨 위 카드를 뽑는다.
    /// 덱이 비었으면 그 플레이어가 패배하고(결과가 기록됨) Err로 결과를 돌려준다.
    /// 이미 끝난 게임이면 아무것도 하지 않고 그 결과를 돌려준다.
    pub fn draw(&mut self, player: PlayerId) -> Result<DrawResult, GameResult>{
        if let Some(result) = self.result() {
            return Err(result);
        }

        let top_card = match self.players()[player as usize].library().top(){
            Some(card) => card,
            None => {
                let result = GameResult::Win(Self::opponent(player));
                self.end_game(result);
                return Err(result);
            }
        };

        match self.move_card(top_card, Place::Hand) {
            Ok(()) => {
                self.emit(Event::CardDrawn { player, card: top_card });
                Ok(DrawResult::Drawn(top_card))
            },
            Err(MoveError::ZoneFull(_)) => {
                //top_card의 존재 여부는 이미 확인했고, 망각존에는 상한이 없으니 패닉이 일어나지 않음
                self.move_card(top_card, Place::Oblivion).unwrap();
                self.emit(Event::CardBurned { player, card: top_card });
                Ok(DrawResult::Burned(top_card))
            },
            // 덱 맨 위 카드는 항상 존재하고 마법사가 아니므로 다른 에러는 생길 수 없다
            Err(e) => unreachable!("draw: 예상하지 못한 이동 에러 {e:?}"),
        }
    }

    /// player의 마법사에게 도구를 장착한다. 도구는 원래 있던 구역에서 빠진다.
    /// 이미 장착한 도구가 있으면 그 도구는 묘지로 간다.
    /// 장착할 카드가 도구인지는 부르는 쪽이 확인해야 한다.
    pub fn equip(&mut self, player: PlayerId, id: CardId) -> Result<(), MoveError> {
        let (from, place) = self.find_card(id).ok_or(MoveError::CardNotExist(id))?;
        if self.players()[from as usize].field().hero() == id {
            return Err(MoveError::CannotMoveHero(id));
        }

        if let Some(old) = self.players()[player as usize].field().tool() {
            if old == id {
                return Ok(()); // 이미 장착한 그 도구: 바뀌는 것 없음
            }
            self.move_card(old, Place::Graveyard)?;
        }

        self.players_mut()[from as usize].zone_mut(place).remove(id);
        self.players_mut()[player as usize].field_mut().equip(id);
        Ok(())
    }

    /// 양쪽에 시작 손패를 나눠 준다. 도중에 게임이 끝나면(덱 부족) 멈춘다.
    pub fn deal_opening_hand(&mut self){
        for player_id in 0..2{
            for _ in 0..OPENING_HAND_SIZE{
                if self.draw(player_id).is_err() {
                    return;
                }
            }
        }
    }

    /// 시작 손패에서 replace를 골라 바꾼다. 아무것도 고르지 않아도(&[]) 멀리건을 마친 것으로 본다.
    /// 바꿀 카드는 손에 둔 채로 새로 뽑고, 그다음 덱에 넣고 섞는다(멀리건 동안 다시 뽑히지 않음).
    /// 새로 뽑은 카드들을 돌려준다.
    pub fn mulligan(&mut self, player_id: PlayerId, replace: &[CardId]) -> Result<Vec<CardId>, MulliganError>{
        // 검사할 때만 잠깐 빌린다 (아래에서 self.draw 등을 불러야 하므로)
        let p = &self.players()[player_id as usize];
        if p.mulligan {return Err(MulliganError::AlreadyMulligan)}

        if p.hand().size() != OPENING_HAND_SIZE {return Err(MulliganError::HandSizeUnmatched(p.hand().size()))}

        // 옮기기 전에 모두 검사한다 (중간에 실패하면 일부만 바뀌므로)
        for (i, &id) in replace.iter().enumerate() {
            if !p.hand().contains(id) {return Err(MulliganError::NotExistInHand(id))}
            if replace[..i].contains(&id) {return Err(MulliganError::DuplicatedMulliganCard(id))}
        }

        // 손패는 최대 5+5=10장, 덱은 30장이라 Burned나 덱 소진은 생기지 않는다
        let mut drawn_cards = vec![];
        for _ in 0..replace.len(){
            if let Ok(DrawResult::Drawn(card)) = self.draw(player_id) {
                drawn_cards.push(card);
            }
        }

        self.shuffle_into_library(replace).map_err(MulliganError::ShuffleFail)?;

        self.players_mut()[player_id as usize].mulligan = true;
        self.emit(Event::MulliganDone { player: player_id });
        Ok(drawn_cards)
    }

    /// active_player의 턴을 시작한다: 재생 → 드로우. (자원 배치부터는 플레이어의 입력)
    /// active_player, turn, phase는 부르는 쪽이 먼저 맞춰 둔다.
    pub(crate) fn start_turn(&mut self){
        let player = self.active_player;
        self.emit(Event::TurnStarted { player, turn: self.turn });

        // 재생: 내 자원존 카드를 언탭하고, 내 필드 카드의 공격 기록을 지운다
        let p = &self.players()[player as usize];
        let mut ids = p.zone(Place::Mana).cards().to_vec();
        ids.extend(p.field().all());
        for id in ids {
            let card = self.card_mut(id).expect("구역에 있는 카드는 저장소에 있다");
            card.tapped = false;
            card.attacked_this_turn = false;
        }
        self.can_place_resource = true;

        let draw_amount = if self.turn == 1 && self.is_first(player){/*선공의 첫 드로우는 1장*/1}else{2};
        for _ in 0..draw_amount{
            if self.draw(player).is_err(){
                return // 덱이 비어 게임이 끝남 (draw가 결과를 기록함)
            }
        }
    }

    /// 손패 1장을 뒷면으로 자원존에 깐다. 턴마다 1번, 카드를 쓰기 전에만 할 수 있다.
    /// 차례 확인은 apply(check_phase)가 한다.
    pub fn place_resource(&mut self, player: PlayerId, card: CardId) -> Result<(), ResourceError>{
        if !self.can_place_resource {return Err(ResourceError::StepClosed)}
        let p = &self.players()[player as usize];
        if !p.hand().contains(card) {return Err(ResourceError::NotInHand(card))}
        if p.is_full(Place::Mana) {return Err(ResourceError::ManaFull)}

        // 위에서 손에 있고 자원존에 자리가 있음을 확인했다
        self.move_card(card, Place::Mana).expect("place_resource: 검사를 통과한 이동");
        let turn = self.turn;
        let c = self.card_mut(card).expect("손에 있던 카드");
        c.face_down = true;
        c.tapped = false;
        c.entered_turn = turn;

        self.can_place_resource = false;
        self.emit(Event::ResourcePlaced { player, card });
        Ok(())
    }

    /// 지금 턴을 마치고 상대의 턴을 시작한다.
    pub(crate) fn end_turn(&mut self){
        let player = self.active_player;
        self.can_place_resource = false;
        // 기간이 이번 턴까지인 부여 효과를 지운다
        let turn = self.turn;
        let ids: Vec<CardId> = self.players().iter()
            .flat_map(|p| p.field().all().collect::<Vec<_>>()).collect();
        for id in ids {
            self.card_mut(id).expect("필드의 카드").enchant.retain(|e| e.until.is_none_or(|t| t > turn));
        }
        self.emit(Event::TurnEnded { player });

        let next = Self::opponent(player);
        self.active_player = next;
        self.turn += 1;
        self.set_phase(Phase::Main(next));
        self.start_turn();
    }
}

/// 자원을 깔지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum ResourceError{
    StepClosed,       // 이번 턴에 이미 깔았거나, 카드를 사용한 뒤
    NotInHand(CardId),// 손에 없는 카드
    ManaFull,         // 자원존이 가득 참
}

#[derive(Debug, PartialEq, Eq)]
pub enum MulliganError{
    HandSizeUnmatched(usize),       // 시작 손패 장수가 아님 (시작 손패를 받기 전 등)
    NotExistInHand(CardId),         // 손에 없는 카드를 골랐음
    DuplicatedMulliganCard(CardId), // 같은 카드를 두 번 골랐음
    AlreadyMulligan,                // 멀리건은 1회
    ShuffleFail(MoveError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDb;
    use crate::player::{Deck, Zone};
    use std::path::Path;

    fn db() -> CardDb {
        CardDb::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/card_db")).unwrap()
    }

    /// 적색 마법사(deck_size 30)에 맞춘 30장 덱으로 시작
    fn game() -> GameState {
        let deck = || Deck::new(1, vec![101; 30]);
        GameState::new(db(), [deck(), deck()], 3).unwrap()
    }

    #[test]
    fn draw_moves_top_card_to_hand() {
        let mut g = game();
        let top = g.players()[0].library().top().unwrap();
        assert_eq!(g.draw(0), Ok(DrawResult::Drawn(top)));
        assert_eq!(g.find_card(top), Some((0, Place::Hand)));
    }

    #[test]
    fn empty_library_loses_and_is_recorded() {
        let mut g = game();
        for _ in 0..30 {
            g.draw(0).unwrap();
        }
        assert_eq!(g.draw(0), Err(GameResult::Win(1)));
        assert_eq!(g.result(), Some(GameResult::Win(1)));
        // 끝난 게임에서는 더 뽑지 않고 같은 결과
        assert_eq!(g.draw(1), Err(GameResult::Win(1)));
    }

    #[test]
    fn full_hand_burns_to_oblivion() {
        let mut g = game();
        for _ in 0..10 {
            assert!(matches!(g.draw(0), Ok(DrawResult::Drawn(_))));
        }
        let top = g.players()[0].library().top().unwrap();
        assert_eq!(g.draw(0), Ok(DrawResult::Burned(top)));
        assert_eq!(g.find_card(top), Some((0, Place::Oblivion)));
    }

    #[test]
    fn opening_hand_is_five_each() {
        let mut g = game();
        g.deal_opening_hand();
        for p in 0..2 {
            assert_eq!(g.players()[p].zone(Place::Hand).size(), OPENING_HAND_SIZE);
            assert_eq!(g.players()[p].library().size(), 30 - OPENING_HAND_SIZE);
        }
        assert_eq!(g.result(), None);
    }

    #[test]
    fn equip_takes_tool_out_of_its_zone_and_tool_takes_no_slot() {
        let mut g = game();
        let tool = g.players()[0].library().top().unwrap();
        g.equip(0, tool).unwrap();
        assert_eq!(g.players()[0].field().tool(), Some(tool));
        assert_eq!(g.find_card(tool), Some((0, Place::Field)));
        assert!(!g.players()[0].library().contains(tool));
        assert_eq!(g.players()[0].zone(Place::Field).size(), 0); // 도구는 칸을 차지하지 않음
    }

    #[test]
    fn re_equip_sends_old_tool_to_graveyard() {
        let mut g = game();
        let first = g.players()[0].library().top().unwrap();
        g.equip(0, first).unwrap();
        let second = g.players()[0].library().top().unwrap();
        g.equip(0, second).unwrap();
        assert_eq!(g.players()[0].field().tool(), Some(second));
        assert_eq!(g.find_card(first), Some((0, Place::Graveyard)));
    }

    #[test]
    fn equipped_tool_can_be_moved_to_graveyard() {
        let mut g = game();
        let tool = g.players()[0].library().top().unwrap();
        g.equip(0, tool).unwrap();
        g.move_card(tool, Place::Graveyard).unwrap();
        assert_eq!(g.players()[0].field().tool(), None);
        assert_eq!(g.find_card(tool), Some((0, Place::Graveyard)));
    }

    /// 시작 손패를 받은 게임
    fn dealt() -> GameState {
        let mut g = game();
        g.deal_opening_hand();
        g
    }

    fn hand(g: &GameState, p: usize) -> Vec<CardId> {
        g.players()[p].hand().cards().to_vec()
    }

    #[test]
    fn mulligan_replaces_chosen_cards() {
        let mut g = dealt();
        let before = hand(&g, 0);
        let replace = &before[..2];

        let drawn = g.mulligan(0, replace).unwrap();
        assert_eq!(drawn.len(), 2);
        let after = hand(&g, 0);
        assert_eq!(after.len(), OPENING_HAND_SIZE);
        for &id in replace {
            assert_eq!(g.find_card(id), Some((0, Place::Library))); // 바꾼 카드는 덱으로
        }
        for id in &drawn {
            assert!(!replace.contains(id)); // 바꾼 카드가 다시 뽑히지 않음
            assert!(after.contains(id));
        }
        assert_eq!(g.players()[0].library().size(), 30 - OPENING_HAND_SIZE);
    }

    #[test]
    fn mulligan_with_nothing_still_counts() {
        let mut g = dealt();
        let before = hand(&g, 0);
        assert_eq!(g.mulligan(0, &[]), Ok(vec![]));
        assert_eq!(hand(&g, 0), before);
        assert_eq!(g.mulligan(0, &[]), Err(MulliganError::AlreadyMulligan));
    }

    #[test]
    fn mulligan_only_once() {
        let mut g = dealt();
        let first = hand(&g, 0)[0];
        g.mulligan(0, &[first]).unwrap();
        let card = hand(&g, 0)[0];
        assert_eq!(g.mulligan(0, &[card]), Err(MulliganError::AlreadyMulligan));
    }

    #[test]
    fn mulligan_rejects_bad_choices_without_changing_anything() {
        let mut g = dealt();
        let before = hand(&g, 0);
        let not_mine = hand(&g, 1)[0];
        assert_eq!(g.mulligan(0, &[before[0], not_mine]), Err(MulliganError::NotExistInHand(not_mine)));
        assert_eq!(g.mulligan(0, &[before[0], before[0]]), Err(MulliganError::DuplicatedMulliganCard(before[0])));
        assert_eq!(hand(&g, 0), before);
        // 실패한 시도는 1회로 세지 않는다
        assert!(g.mulligan(0, &[before[0]]).is_ok());
    }

    #[test]
    fn mulligan_before_opening_hand_is_rejected() {
        let mut g = game();
        assert_eq!(g.mulligan(0, &[]), Err(MulliganError::HandSizeUnmatched(0)));
    }

    // ---- 턴 진행 ----

    use crate::engine::action::{Action, ActionError};
    use crate::engine::game_state::Phase;

    /// 양쪽이 멀리건을 마쳐 선공의 첫 턴이 시작된 게임
    fn playing() -> GameState {
        let mut g = game();
        g.start();
        g.apply(0, Action::Mulligan { replace: vec![] }).unwrap();
        g.apply(1, Action::Mulligan { replace: vec![] }).unwrap();
        g
    }

    #[test]
    fn first_turn_starts_after_both_mulligans_and_draws_one() {
        let mut g = game();
        g.start();
        let first = g.first_player();
        g.apply(0, Action::Mulligan { replace: vec![] }).unwrap();
        let events = g.apply(1, Action::Mulligan { replace: vec![] }).unwrap();

        assert_eq!(g.phase(), Phase::Main(first));
        assert_eq!(g.turn(), 1);
        assert_eq!(g.players()[first as usize].hand().size(), OPENING_HAND_SIZE + 1);
        assert_eq!(g.players()[GameState::opponent(first) as usize].hand().size(), OPENING_HAND_SIZE);
        // 순서: 멀리건 완료 → 단계 변경 → 턴 시작 → 드로우
        let start = events.iter().position(|e| *e == Event::TurnStarted { player: first, turn: 1 }).unwrap();
        assert!(matches!(events[start - 1], Event::PhaseChanged(Phase::Main(p)) if p == first));
        assert!(matches!(events[start + 1], Event::CardDrawn { player, .. } if player == first));
        assert_eq!(events.len(), start + 2);
    }

    #[test]
    fn end_turn_passes_to_opponent_who_draws_two() {
        let mut g = playing();
        let first = g.first_player();
        let second = GameState::opponent(first);
        let events = g.apply(first, Action::EndTurn).unwrap();

        assert_eq!(g.phase(), Phase::Main(second));
        assert_eq!(g.active_player(), second);
        assert_eq!(g.turn(), 2);
        assert_eq!(g.players()[second as usize].hand().size(), OPENING_HAND_SIZE + 2);
        assert_eq!(events[0], Event::TurnEnded { player: first });
        assert!(events.contains(&Event::TurnStarted { player: second, turn: 2 }));
        let drawn = events.iter().filter(|e| matches!(e, Event::CardDrawn { player, .. } if *player == second)).count();
        assert_eq!(drawn, 2);

        // 다시 선공 차례: 이번에는 2장
        g.apply(second, Action::EndTurn).unwrap();
        assert_eq!(g.turn(), 3);
        assert_eq!(g.players()[first as usize].hand().size(), OPENING_HAND_SIZE + 1 + 2);
    }

    #[test]
    fn only_active_player_can_act() {
        let mut g = playing();
        let second = GameState::opponent(g.first_player());
        let card = hand(&g, second as usize)[0];
        assert_eq!(g.apply(second, Action::EndTurn), Err(ActionError::UnmatchedPlayer));
        assert_eq!(g.apply(second, Action::PlaceResource(card)), Err(ActionError::UnmatchedPlayer));
        assert_eq!(g.apply(second, Action::Mulligan { replace: vec![] }), Err(ActionError::UnmatchedPhase));
    }

    #[test]
    fn actions_before_first_turn_are_rejected() {
        let mut g = game();
        g.start();
        let card = hand(&g, 0)[0];
        assert_eq!(g.apply(0, Action::EndTurn), Err(ActionError::UnmatchedPhase));
        assert_eq!(g.apply(0, Action::PlaceResource(card)), Err(ActionError::UnmatchedPhase));
    }

    #[test]
    fn place_resource_puts_card_face_down_once_per_turn() {
        let mut g = playing();
        let p = g.first_player();
        let cards = hand(&g, p as usize);

        let events = g.apply(p, Action::PlaceResource(cards[0])).unwrap();
        assert_eq!(events, vec![Event::ResourcePlaced { player: p, card: cards[0] }]);
        assert_eq!(g.find_card(cards[0]), Some((p, Place::Mana)));
        let c = g.card(cards[0]).unwrap();
        assert!(c.face_down && !c.tapped);
        assert_eq!(c.entered_turn, 1);

        assert_eq!(g.apply(p, Action::PlaceResource(cards[1])),
                   Err(ActionError::Resource(ResourceError::StepClosed)));
        assert_eq!(g.find_card(cards[1]), Some((p, Place::Hand)));
    }

    #[test]
    fn place_resource_rejects_card_not_in_hand() {
        let mut g = playing();
        let p = g.first_player();
        let other = hand(&g, GameState::opponent(p) as usize)[0];
        let before = hand(&g, p as usize);
        assert_eq!(g.apply(p, Action::PlaceResource(other)),
                   Err(ActionError::Resource(ResourceError::NotInHand(other))));
        assert_eq!(hand(&g, p as usize), before);
        // 실패한 시도는 기회를 쓰지 않는다
        assert!(g.apply(p, Action::PlaceResource(before[0])).is_ok());
    }

    #[test]
    fn can_place_again_next_turn_until_mana_full() {
        let mut g = playing();
        let p = g.first_player();
        let o = GameState::opponent(p);
        // 적색 마법사의 자원존 상한은 5장
        for _ in 0..5 {
            let card = hand(&g, p as usize)[0];
            g.apply(p, Action::PlaceResource(card)).unwrap();
            g.apply(p, Action::EndTurn).unwrap();
            g.apply(o, Action::EndTurn).unwrap();
        }
        assert_eq!(g.players()[p as usize].zone(Place::Mana).size(), 5);
        let card = hand(&g, p as usize)[0];
        assert_eq!(g.apply(p, Action::PlaceResource(card)),
                   Err(ActionError::Resource(ResourceError::ManaFull)));
    }

    #[test]
    fn own_resources_and_attacks_reset_at_own_turn_start() {
        let mut g = playing();
        let p = g.first_player();
        let o = GameState::opponent(p);
        let card = hand(&g, p as usize)[0];
        g.apply(p, Action::PlaceResource(card)).unwrap();
        let hero = g.players()[p as usize].field().hero();
        g.card_mut(card).unwrap().tapped = true;
        g.card_mut(hero).unwrap().attacked_this_turn = true;

        g.apply(p, Action::EndTurn).unwrap();
        // 상대 턴에는 그대로
        assert!(g.card(card).unwrap().tapped);
        assert!(g.card(hero).unwrap().attacked_this_turn);

        g.apply(o, Action::EndTurn).unwrap();
        assert!(!g.card(card).unwrap().tapped);
        assert!(!g.card(hero).unwrap().attacked_this_turn);
    }

    #[test]
    fn empty_library_at_turn_start_ends_game() {
        let mut g = playing();
        let p = g.first_player();
        let o = GameState::opponent(p);
        // 상대 덱을 비운다
        while let Some(id) = g.players()[o as usize].library().top() {
            g.move_card(id, Place::Oblivion).unwrap();
        }
        let events = g.apply(p, Action::EndTurn).unwrap();
        assert_eq!(g.result(), Some(GameResult::Win(p)));
        assert_eq!(g.phase(), Phase::GameOver(GameResult::Win(p)));
        assert!(events.contains(&Event::GameEnded(GameResult::Win(p))));
        assert_eq!(g.apply(o, Action::EndTurn), Err(ActionError::GameOver(GameResult::Win(p))));
    }
}

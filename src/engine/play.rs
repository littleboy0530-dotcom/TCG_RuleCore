//! 카드 사용(cast)과 전투(attack), 피해와 파괴 처리
use crate::card::{CardId, Keyword, Kind};
use crate::player::{Place, PlayerId, Zone};

use super::{event::Event, game_state::{GameResult, GameState}, payment::PayError};

impl GameState {
    /// 손패의 카드를 X=x로 사용한다. 비용은 pay(고른 자원) 또는 엔진이 골라 낸다.
    /// 검사를 모두 통과한 뒤에만 지불하고 옮기므로, 실패하면 아무것도 바뀌지 않는다.
    /// targets: 효과의 Chosen 대상들 (효과 처리 순서대로)
    pub fn cast(&mut self, player: PlayerId, card: CardId, x: u8,
                pay: Option<&[CardId]>, targets: &[CardId]) -> Result<(), CastError> {
        if !self.players()[player as usize].hand().contains(card) {
            return Err(CastError::NotInHand(card));
        }
        let def = self.card(card).expect("손에 있는 카드").def.clone();
        match def.kind {
            Kind::Spell { lasting } if lasting > 0 => return Err(CastError::Unsupported),
            Kind::Player(_) => return Err(CastError::Unsupported),
            Kind::Minion { .. } if self.players()[player as usize].is_full(Place::Field) => {
                return Err(CastError::FieldFull)
            }
            _ => {}
        }
        if x > 0 && !def.cost.has_x() {
            return Err(CastError::XNotAllowed);
        }
        self.check_targets(player, card, targets).map_err(CastError::Target)?;

        let cost = self.cost_of(player, card, x);
        self.pay(player, &cost, pay).map_err(CastError::Pay)?;

        // ---- 여기부터는 실패하지 않는다 ----
        self.can_place_resource = false;
        self.emit(Event::CardPlayed { player, card, x });
        let turn = self.turn;
        match def.kind {
            Kind::Minion { .. } => {
                self.move_card(card, Place::Field).expect("칸이 있음을 확인했다");
                let c = self.card_mut(card).expect("방금 옮긴 카드");
                c.entered_turn = turn;
                c.face_down = false;
                c.controller = player;
                self.on_play(player, card, x, targets);
            }
            Kind::Tool { .. } => {
                self.equip(player, card).expect("손의 도구는 장착할 수 있다");
                let c = self.card_mut(card).expect("방금 장착한 카드");
                c.entered_turn = turn;
                c.face_down = false;
                self.on_play(player, card, x, targets);
                self.check_deaths(player);
            }
            Kind::Spell { .. } => {
                self.on_play(player, card, x, targets);
                // 사용한 주문은 묘지로 (효과로 이미 다른 곳에 갔으면 그대로)
                if self.find_card(card) == Some((player, Place::Hand)) {
                    self.move_card(card, Place::Graveyard).expect("묘지는 넉넉하다");
                }
            }
            Kind::Player(_) => unreachable!("위에서 거부했다"),
        }
        Ok(())
    }

    /// attacker로 target을 공격한다. 공격자와 대상(소환수)은 동시에 서로의 공격력만큼 피해를 준다.
    /// 마법사는 장착한 도구로 공격하며, 공격할 때마다 도구의 내구도가 1 준다.
    /// 공격받은 마법사는 반격하지 않는다.
    pub fn attack(&mut self, player: PlayerId, attacker: CardId, target: CardId) -> Result<(), AttackError> {
        let opponent = Self::opponent(player);
        let my_hero = self.players()[player as usize].field().hero();
        let their_hero = self.players()[opponent as usize].field().hero();

        // 공격자: 내 필드의 소환수 또는 내 마법사
        if self.find_card(attacker) != Some((player, Place::Field)) {
            return Err(AttackError::NotMyAttacker(attacker));
        }
        let a = self.card(attacker).expect("필드의 카드");
        let tool = self.players()[player as usize].field().tool();
        let power = match a.def.kind {
            Kind::Minion { .. } => {
                if a.entered_turn == self.turn && !a.has_keyword(Keyword::Charge) {
                    return Err(AttackError::SummoningSick);
                }
                a.attack()
            }
            Kind::Player(_) => match tool {
                Some(t) => self.card(t).expect("장착한 도구").attack(),
                None => return Err(AttackError::NoWeapon),
            },
            _ => return Err(AttackError::NotMyAttacker(attacker)), // 도구는 직접 공격하지 않는다
        };
        if a.attacked_this_turn {
            return Err(AttackError::AlreadyAttacked);
        }
        if power == 0 {
            return Err(AttackError::NoAttackPower);
        }

        // 대상: 상대 필드의 소환수 또는 상대 마법사
        let target_ok = self.find_card(target) == Some((opponent, Place::Field))
            && (target == their_hero
                || matches!(self.card(target).expect("필드의 카드").def.kind, Kind::Minion { .. }));
        if !target_ok {
            return Err(AttackError::InvalidTarget(target));
        }
        let counter = if target == their_hero { 0 } else { self.card(target).unwrap().attack() };

        // ---- 여기부터는 실패하지 않는다 ----
        self.can_place_resource = false;
        self.card_mut(attacker).unwrap().attacked_this_turn = true;
        self.emit(Event::Attacked { attacker, target });
        if attacker == my_hero {
            let t = tool.expect("도구를 확인했다");
            self.card_mut(t).unwrap().damage += 1; // 도구 능력(직접 공격) 발동: 내구도 1 감소
        }
        // 동시에 피해를 주고, 그다음 죽음을 처리한다
        self.deal_damage(target, power);
        if counter > 0 {
            self.deal_damage(attacker, counter);
        }
        self.check_deaths(player);
        Ok(())
    }

    /// 카드에 피해를 준다. 죽음은 check_deaths가 처리한다.
    pub(crate) fn deal_damage(&mut self, card: CardId, amount: u16) {
        if amount == 0 {
            return;
        }
        let c = self.card_mut(card).expect("deal_damage: 없는 카드");
        c.damage = c.damage.saturating_add(amount);
        self.emit(Event::Damaged { card, amount });
    }

    /// 체력(내구도)이 0 이하인 필드 카드를 파괴하고, 마법사가 쓰러졌으면 게임을 끝낸다.
    /// 두 마법사가 함께 쓰러지면 acting(이 일을 일으킨 플레이어)이 진다.
    /// 파괴된 카드들을 돌려준다(파괴시 발동용).
    pub(crate) fn check_deaths(&mut self, acting: PlayerId) -> Vec<CardId> {
        let mut dead = vec![];
        let mut heroes_dead = [false; 2];
        for p in 0..2 {
            let field = self.players()[p].field();
            let hero = field.hero();
            for id in field.all() {
                if self.card(id).expect("필드의 카드").is_dead() {
                    if id == hero { heroes_dead[p] = true } else { dead.push(id) }
                }
            }
        }
        for &id in &dead {
            let controller = self.card(id).expect("필드의 카드").controller;
            self.destroy(id);
            self.queue_on_death(id, controller);
        }
        match heroes_dead {
            [true, true] => self.end_game(GameResult::Win(Self::opponent(acting))),
            [true, false] => self.end_game(GameResult::Win(1)),
            [false, true] => self.end_game(GameResult::Win(0)),
            [false, false] => {}
        }
        dead
    }

    /// 필드의 카드를 파괴해 주인의 묘지로 보낸다. 묘지로 간 카드는 상태가 초기화된다.
    pub(crate) fn destroy(&mut self, card: CardId) {
        self.move_card(card, Place::Graveyard).expect("destroy: 마법사가 아닌 필드 카드");
        self.card_mut(card).unwrap().reset();
        self.emit(Event::Destroyed { card });
    }
}

/// 카드를 사용하지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum CastError {
    NotInHand(CardId),
    Unsupported,      // 아직 구현하지 않은 종류 (지속 주문)
    FieldFull,        // 소환수를 놓을 칸이 없음
    XNotAllowed,      // X가 없는 카드에 X를 줌
    Target(TargetError),
    Pay(PayError),
}

/// 공격하지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum AttackError {
    NotMyAttacker(CardId),  // 내 필드의 소환수나 내 마법사가 아님
    SummoningSick,          // 이번 턴에 나온 소환수 (돌진 없음)
    NoWeapon,               // 도구를 장착하지 않은 마법사
    AlreadyAttacked,        // 이번 턴에 이미 공격함
    NoAttackPower,          // 공격력 0
    InvalidTarget(CardId),  // 상대 소환수나 상대 마법사가 아님
}

pub use super::effect::TargetError;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{Ability, Amount, CardDb, CardDef, ColorSet, CostDef, Effect, Filter, KindTag,
                      Side, Symbol, Target, Trigger};
    use crate::engine::action::{Action, ActionError};
    use crate::engine::game_state::Phase;
    use crate::player::{Deck, Zone};
    use std::path::Path;

    const RED: Symbol = Symbol::Color(ColorSet(1));
    const MINION: u16 = 201; // 적1 + 1, 2/2
    const TOOL: u16 = 501;   // 적1, 공격력 3, 내구도 2
    const DEATHRATTLE: u16 = 202; // 적1 + 1, 1/1, 파괴시 상대 마법사에게 피해 2
    // 기존 카드: 101 적1 1/1 돌진, 102 적X+1 무작위 적 피해 3 × X, 301 녹3+3 6/7, 901 무색3 2/4 사용시 회복 5

    fn enemy_hero() -> Filter {
        Filter { side: Side::Enemy, kind: vec![KindTag::Player], keyword: vec![], place: Some(Place::Field) }
    }

    fn db() -> CardDb {
        let dir = CardDb::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/card_db")).unwrap();
        let mut defs: Vec<CardDef> = dir.iter().map(|d| (**d).clone()).collect();
        let def = |id, name: &str, cost, kind, abilities| CardDef {
            id, name: name.into(), cost: CostDef { fixed: cost, per_x: vec![] },
            kind, keywords: vec![], abilities,
        };
        defs.push(def(MINION, "2/2", vec![RED, Symbol::NonColor], Kind::Minion { attack: 2, health: 2 }, vec![]));
        defs.push(def(TOOL, "도끼", vec![RED], Kind::Tool { durability: 2, attack: 3 }, vec![]));
        defs.push(def(DEATHRATTLE, "유언", vec![RED, Symbol::NonColor], Kind::Minion { attack: 1, health: 1 },
            vec![Ability::Triggered { trigger: Trigger::OnDeath, effect: Effect::Damage {
                target: Target::All(enemy_hero()), amount: Amount::Fixed(2) } }]));
        CardDb::from_defs(defs).unwrap()
    }

    /// 선공의 첫 턴. (게임, 선공, 후공)
    fn playing() -> (GameState, PlayerId, PlayerId) {
        let deck = || Deck::new(1, vec![101, 102, 301, 901, MINION, TOOL, DEATHRATTLE, 101, 102, 901].repeat(3));
        let mut g = GameState::new(db(), [deck(), deck()], 11).unwrap();
        g.start();
        g.apply(0, Action::Mulligan { replace: vec![] }).unwrap();
        g.apply(1, Action::Mulligan { replace: vec![] }).unwrap();
        g.take_events();
        let p = g.first_player();
        (g, p, GameState::opponent(p))
    }

    /// p의 덱이나 손에서 def 카드를 하나 꺼내 to로 옮긴다
    fn take(g: &mut GameState, p: PlayerId, def: u16, to: Place) -> CardId {
        let pl = &g.players()[p as usize];
        let id = *pl.library().cards().iter().chain(pl.hand().cards())
            .find(|&&id| g.card(id).unwrap().def.id == def && g.find_card(id) != Some((p, to)))
            .expect("덱에 그 카드가 없음");
        g.move_card(id, to).unwrap();
        id
    }

    fn hand_card(g: &mut GameState, p: PlayerId, def: u16) -> CardId { take(g, p, def, Place::Hand) }

    /// 지난 턴부터 있던 필드의 소환수 (소환 턴 제약 없음)
    fn on_field(g: &mut GameState, p: PlayerId, def: u16) -> CardId {
        let id = take(g, p, def, Place::Field);
        g.card_mut(id).unwrap().entered_turn = 0;
        id
    }

    /// 적색 자원 n장
    fn red_mana(g: &mut GameState, p: PlayerId, n: usize) {
        for _ in 0..n { take(g, p, 101, Place::Mana); }
    }

    fn cast(g: &mut GameState, p: PlayerId, card: CardId, x: u8, targets: Vec<CardId>) -> Result<Vec<Event>, ActionError> {
        g.apply(p, Action::Cast { card, x, pay: None, targets })
    }

    fn hero(g: &GameState, p: PlayerId) -> CardId { g.players()[p as usize].field().hero() }

    // ---- 카드 사용 ----

    #[test]
    fn summon_minion_pays_and_enters_field() {
        let (mut g, p, _) = playing();
        red_mana(&mut g, p, 1);
        let m = hand_card(&mut g, p, MINION);
        // 적1 + 1 → 적색 마법사 감소 → 1
        let events = cast(&mut g, p, m, 0, vec![]).unwrap();
        assert_eq!(g.find_card(m), Some((p, Place::Field)));
        assert_eq!(g.card(m).unwrap().entered_turn, g.turn());
        assert!(matches!(events[0], Event::ManaPaid { .. }));
        assert_eq!(events[1], Event::CardPlayed { player: p, card: m, x: 0 });
        // 카드를 쓴 뒤에는 자원을 깔 수 없다
        let other = hand_card(&mut g, p, 101);
        assert_eq!(g.apply(p, Action::PlaceResource(other)),
                   Err(ActionError::Resource(crate::engine::ops::ResourceError::StepClosed)));
    }

    #[test]
    fn cast_failures_change_nothing() {
        let (mut g, p, o) = playing();
        let m = hand_card(&mut g, p, MINION);
        assert_eq!(cast(&mut g, p, m, 0, vec![]), Err(ActionError::Cast(CastError::Pay(PayError::CannotPay))));
        assert_eq!(g.find_card(m), Some((p, Place::Hand)));
        assert!(g.can_place_resource); // 실패한 사용은 자원 배치를 막지 않는다

        let theirs = hand_card(&mut g, o, MINION);
        assert_eq!(cast(&mut g, p, theirs, 0, vec![]), Err(ActionError::Cast(CastError::NotInHand(theirs))));
        red_mana(&mut g, p, 2);
        assert_eq!(cast(&mut g, p, m, 1, vec![]), Err(ActionError::Cast(CastError::XNotAllowed)));
        assert_eq!(g.apply(o, Action::Cast { card: theirs, x: 0, pay: None, targets: vec![] }),
                   Err(ActionError::UnmatchedPlayer));
        assert!(g.usable_resources(p).len() == 2);
    }

    #[test]
    fn full_field_rejects_minion() {
        let (mut g, p, _) = playing();
        for _ in 0..5 { on_field(&mut g, p, 101); }
        red_mana(&mut g, p, 1);
        let m = hand_card(&mut g, p, MINION);
        assert_eq!(cast(&mut g, p, m, 0, vec![]), Err(ActionError::Cast(CastError::FieldFull)));
    }

    #[test]
    fn x_spell_hits_random_enemies_and_skips_the_dead() {
        // 시나리오 3: 적색 자원 3장, 상대 필드에 2/2와 무색 2/4. 적X+1을 X=3으로 (감소 후 적2 + 1)
        let (mut g, p, o) = playing();
        red_mana(&mut g, p, 3);
        let small = on_field(&mut g, o, MINION);
        let big = on_field(&mut g, o, 901);
        let spell = hand_card(&mut g, p, 102);
        let events = cast(&mut g, p, spell, 3, vec![]).unwrap();

        let hits: Vec<CardId> = events.iter().filter_map(|e| match e {
            Event::Damaged { card, amount: 3 } => Some(*card), _ => None }).collect();
        assert_eq!(hits.len(), 3);
        for &h in &hits {
            assert!([small, big, hero(&g, o)].contains(&h));
        }
        // 2/2는 한 번 맞으면 죽고 그 뒤로는 대상이 되지 않는다
        assert!(hits.iter().filter(|&&h| h == small).count() <= 1);
        if hits.contains(&small) {
            assert_eq!(g.find_card(small), Some((o, Place::Graveyard)));
        }
        assert_eq!(g.find_card(spell), Some((p, Place::Graveyard))); // 쓴 주문은 묘지로
        assert!(g.usable_resources(p).is_empty());
    }

    #[test]
    fn chosen_target_is_checked_and_healed() {
        let (mut g, p, o) = playing();
        let me = hero(&g, p);
        g.card_mut(me).unwrap().damage = 10;
        // 무색 3 → 감소 없음
        red_mana(&mut g, p, 3);
        let healer = hand_card(&mut g, p, 901);
        assert_eq!(cast(&mut g, p, healer, 0, vec![]),
                   Err(ActionError::Cast(CastError::Target(TargetError::WrongCount { needed: 1, given: 0 }))));
        let in_hand = hand_card(&mut g, o, 101);
        assert_eq!(cast(&mut g, p, healer, 0, vec![in_hand]),
                   Err(ActionError::Cast(CastError::Target(TargetError::Invalid(in_hand)))));

        let events = cast(&mut g, p, healer, 0, vec![me]).unwrap();
        assert_eq!(g.card(me).unwrap().damage, 5);
        assert!(events.contains(&Event::Healed { card: me, amount: 5 }));
    }

    #[test]
    fn tool_is_equipped_by_casting() {
        let (mut g, p, _) = playing();
        red_mana(&mut g, p, 1);
        let axe = hand_card(&mut g, p, TOOL);
        cast(&mut g, p, axe, 0, vec![]).unwrap();
        assert_eq!(g.players()[p as usize].field().tool(), Some(axe));
    }

    // ---- 전투 ----

    fn attack(g: &mut GameState, p: PlayerId, attacker: CardId, target: CardId) -> Result<Vec<Event>, ActionError> {
        g.apply(p, Action::Attack { attacker, target })
    }

    #[test]
    fn new_minion_cannot_attack_unless_charge() {
        // 시나리오 1, 2의 공격 부분
        let (mut g, p, o) = playing();
        red_mana(&mut g, p, 3);
        let m = hand_card(&mut g, p, MINION);
        let charge = hand_card(&mut g, p, 101);
        cast(&mut g, p, m, 0, vec![]).unwrap();
        cast(&mut g, p, charge, 0, vec![]).unwrap();
        let enemy = hero(&g, o);

        assert_eq!(attack(&mut g, p, m, enemy), Err(ActionError::Attack(AttackError::SummoningSick)));
        attack(&mut g, p, charge, enemy).unwrap();
        assert_eq!(g.card(enemy).unwrap().damage, 1);
        assert_eq!(attack(&mut g, p, charge, enemy), Err(ActionError::Attack(AttackError::AlreadyAttacked)));

        // 다음 내 턴에는 공격할 수 있다
        g.apply(p, Action::EndTurn).unwrap();
        g.apply(o, Action::EndTurn).unwrap();
        attack(&mut g, p, m, enemy).unwrap();
        assert_eq!(g.card(enemy).unwrap().damage, 3);
    }

    #[test]
    fn minions_damage_each_other() {
        let (mut g, p, o) = playing();
        let mine = on_field(&mut g, p, MINION);  // 2/2
        let theirs = on_field(&mut g, o, 901);   // 2/4
        let events = attack(&mut g, p, mine, theirs).unwrap();
        assert_eq!(events[0], Event::Attacked { attacker: mine, target: theirs });
        assert_eq!(g.find_card(mine), Some((p, Place::Graveyard)));
        assert_eq!(g.card(mine).unwrap().damage, 0); // 묘지로 가면 초기화
        assert_eq!(g.card(theirs).unwrap().damage, 2);
        assert!(events.contains(&Event::Destroyed { card: mine }));
    }

    #[test]
    fn attack_target_rules() {
        let (mut g, p, o) = playing();
        let mine = on_field(&mut g, p, MINION);
        let mine2 = on_field(&mut g, p, MINION);
        let their_hand = hand_card(&mut g, o, MINION);
        assert_eq!(attack(&mut g, p, mine, mine2), Err(ActionError::Attack(AttackError::InvalidTarget(mine2))));
        assert_eq!(attack(&mut g, p, mine, their_hand), Err(ActionError::Attack(AttackError::InvalidTarget(their_hand))));
        let theirs = on_field(&mut g, o, MINION);
        let (mine_hero, enemy) = (hero(&g, p), hero(&g, o));
        assert_eq!(attack(&mut g, p, theirs, enemy), Err(ActionError::Attack(AttackError::NotMyAttacker(theirs))));
        assert_eq!(attack(&mut g, p, mine_hero, theirs), Err(ActionError::Attack(AttackError::NoWeapon)));
    }

    #[test]
    fn hero_attacks_with_tool_and_tool_wears_out() {
        let (mut g, p, o) = playing();
        let me = hero(&g, p);
        let axe = take(&mut g, p, TOOL, Place::Hand);
        g.equip(p, axe).unwrap();
        let theirs = on_field(&mut g, o, 901); // 2/4

        // 마법사가 소환수를 치면 반격을 받는다. 도구 내구도 2 → 1
        attack(&mut g, p, me, theirs).unwrap();
        assert_eq!(g.card(theirs).unwrap().damage, 3);
        assert_eq!(g.card(me).unwrap().damage, 2);
        assert_eq!(g.card(axe).unwrap().health(), 1);

        g.apply(p, Action::EndTurn).unwrap();
        g.apply(o, Action::EndTurn).unwrap();
        // 마법사를 치면 반격이 없다. 내구도 0 → 파괴
        let enemy = hero(&g, o);
        attack(&mut g, p, me, enemy).unwrap();
        assert_eq!(g.card(enemy).unwrap().damage, 3);
        assert_eq!(g.card(me).unwrap().damage, 2);
        assert_eq!(g.players()[p as usize].field().tool(), None);
        assert_eq!(g.find_card(axe), Some((p, Place::Graveyard)));
    }

    #[test]
    fn killing_enemy_wizard_wins() {
        let (mut g, p, o) = playing();
        let enemy = hero(&g, o);
        g.card_mut(enemy).unwrap().damage = 29;
        let charge = on_field(&mut g, p, 101);
        let events = attack(&mut g, p, charge, enemy).unwrap();
        assert_eq!(g.result(), Some(GameResult::Win(p)));
        assert_eq!(g.phase(), Phase::GameOver(GameResult::Win(p)));
        assert!(events.contains(&Event::GameEnded(GameResult::Win(p))));
    }

    #[test]
    fn both_wizards_down_means_acting_player_loses() {
        let (mut g, p, o) = playing();
        let (a, b) = (hero(&g, p), hero(&g, o));
        g.deal_damage(a, 30);
        g.deal_damage(b, 30);
        g.check_deaths(p);
        assert_eq!(g.result(), Some(GameResult::Win(o)));
    }

    #[test]
    fn on_death_trigger_runs_after_combat() {
        let (mut g, p, o) = playing();
        let mine = on_field(&mut g, p, DEATHRATTLE); // 1/1, 파괴시 상대 마법사에게 2
        let theirs = on_field(&mut g, o, MINION);
        let events = attack(&mut g, p, mine, theirs).unwrap();
        let destroyed = events.iter().position(|e| *e == Event::Destroyed { card: mine }).unwrap();
        let hit = events.iter().position(|e| *e == Event::Damaged { card: hero(&g, o), amount: 2 }).unwrap();
        assert!(destroyed < hit);
        assert_eq!(g.card(hero(&g, o)).unwrap().damage, 2);
    }
}

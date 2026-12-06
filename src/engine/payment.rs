//! 비용 계산과 지불: 비용 감소, 쓸 수 있는 자원, 자원 배정(매칭), 탭.
use crate::card::{CardId, ColorSet, Symbol};
use crate::player::{Modifier, Place, PlayerId};

use super::{event::Event, game_state::GameState};

impl GameState {
    /// player가 card를 X=x로 낼 때 실제로 내야 하는 기호 목록.
    /// X를 먼저 펼친 뒤 마법사 패시브의 비용 감소를 적용한다.
    pub fn cost_of(&self, player: PlayerId, card: CardId, x: u8) -> Vec<Symbol> {
        let mut cost = self.card(card).expect("cost_of: 없는 카드").def.cost.expand(x);

        let hero = self.players()[player as usize].field().hero();
        let wizard = self.card(hero).expect("마법사는 항상 있다").def.clone();
        if let Some(w) = wizard.as_wizard() {
            for m in &w.modifiers {
                match m {
                    Modifier::CostReduction { colors, amount } => {
                        reduce_cost(&mut cost, ColorSet::from_color(&[*colors]), *amount);
                    }
                }
            }
        }
        cost
    }

    /// 지금 탭해서 마나를 낼 수 있는 player의 자원들 (깐 순서).
    /// 탭된 자원과, 이번 턴에 깔린 다색 자원은 빠진다.
    pub fn usable_resources(&self, player: PlayerId) -> Vec<CardId> {
        self.players()[player as usize].zone(Place::Mana).cards().iter().copied()
            .filter(|&id| {
                let c = self.card(id).expect("자원존의 카드는 저장소에 있다");
                let multicolor = resource_colors(self, id).0.count_ones() >= 2;
                !c.tapped && !(multicolor && c.entered_turn == self.turn)
            })
            .collect()
    }

    /// 지금 자원으로 cost를 낼 수 있는지
    pub fn can_pay(&self, player: PlayerId, cost: &[Symbol]) -> bool {
        let usable = self.usable_resources(player);
        find_payment(cost, &self.with_colors(&usable)).is_some()
    }

    /// cost를 내고 쓴 자원을 탭한다. 쓴 자원을 기호 순서대로 돌려준다.
    /// chosen이 있으면 그 자원들로만(정확히 기호 수만큼) 내고, 없으면 엔진이 고른다.
    /// 실패하면 아무것도 탭하지 않는다.
    pub fn pay(&mut self, player: PlayerId, cost: &[Symbol], chosen: Option<&[CardId]>) -> Result<Vec<CardId>, PayError> {
        let usable = self.usable_resources(player);

        let pool = match chosen {
            None => usable,
            Some(chosen) => {
                if chosen.len() != cost.len() {
                    return Err(PayError::WrongCount { needed: cost.len(), given: chosen.len() });
                }
                for (i, &id) in chosen.iter().enumerate() {
                    if chosen[..i].contains(&id) {return Err(PayError::Duplicated(id))}
                    if !usable.contains(&id) {return Err(PayError::NotUsable(id))}
                }
                chosen.to_vec()
            }
        };

        let paid = find_payment(cost, &self.with_colors(&pool)).ok_or(PayError::CannotPay)?;
        for &id in &paid {
            self.card_mut(id).expect("자원존의 카드").tapped = true;
        }
        if !paid.is_empty() {
            self.emit(Event::ManaPaid { player, cards: paid.clone() });
        }
        Ok(paid)
    }

    fn with_colors(&self, ids: &[CardId]) -> Vec<(CardId, ColorSet)> {
        ids.iter().map(|&id| (id, resource_colors(self, id))).collect()
    }
}

/// 자원으로 깔린 카드가 내는 색 = 그 카드의 색. 비어 있으면 무색 자원.
fn resource_colors(game: &GameState, id: CardId) -> ColorSet {
    game.card(id).expect("자원존의 카드").def.cost.to_colorset()
}

/// 이 기호를 이 색의 자원으로 낼 수 있는지
fn pays(symbol: Symbol, colors: ColorSet) -> bool {
    match symbol {
        Symbol::NonColor => true,
        Symbol::Color(set) => (set & colors).0 != 0,
    }
}

/// color가 든 Color 기호를 amount개 지운다. 단색 기호를 먼저 지운다.
/// 원래 기호가 1개 이상이면 최소 1개는 남긴다. NonColor는 줄이지 않는다.
pub fn reduce_cost(cost: &mut Vec<Symbol>, color: ColorSet, amount: u8) {
    for _ in 0..amount {
        if cost.len() <= 1 {
            return;
        }
        let has = |s: &Symbol, pure: bool| match s {
            Symbol::Color(set) => (*set & color).0 != 0 && (!pure || *set == color),
            Symbol::NonColor => false,
        };
        let pos = cost.iter().position(|s| has(s, true))
            .or_else(|| cost.iter().position(|s| has(s, false)));
        match pos {
            Some(i) => { cost.remove(i); }
            None => return,
        }
    }
}

/// 기호마다 서로 다른 자원을 하나씩 배정한다(이분 매칭). 못 하면 None.
/// 돌려주는 목록은 cost와 같은 순서다.
/// 고를 수 있으면 무색 → 단색 → 다색 자원 순으로 써서 쓸모가 많은 자원을 남긴다.
pub fn find_payment(cost: &[Symbol], resources: &[(CardId, ColorSet)]) -> Option<Vec<CardId>> {
    if cost.len() > resources.len() {
        return None;
    }
    let mut res: Vec<(CardId, ColorSet)> = resources.to_vec();
    res.sort_by_key(|&(_, c)| c.0.count_ones()); // 안정 정렬: 같은 색 수면 깐 순서

    // 까다로운 기호(색이 적은 Color)부터 배정한다. NonColor는 마지막
    let mut order: Vec<usize> = (0..cost.len()).collect();
    order.sort_by_key(|&i| match cost[i] {
        Symbol::Color(set) => set.0.count_ones(),
        Symbol::NonColor => u32::MAX,
    });

    let mut owner: Vec<Option<usize>> = vec![None; res.len()]; // 자원 j를 쓰는 기호
    for &i in &order {
        let mut seen = vec![false; res.len()];
        if !augment(i, cost, &res, &mut owner, &mut seen) {
            return None;
        }
    }

    let mut result = vec![0; cost.len()];
    for (j, o) in owner.iter().enumerate() {
        if let Some(i) = o {
            result[*i] = res[j].0;
        }
    }
    Some(result)
}

fn augment(i: usize, cost: &[Symbol], res: &[(CardId, ColorSet)],
           owner: &mut Vec<Option<usize>>, seen: &mut Vec<bool>) -> bool {
    for j in 0..res.len() {
        // 비어 있는 자원이 있으면 다른 배정을 건드리지 않고 그것을 쓴다
        if owner[j].is_none() && !seen[j] && pays(cost[i], res[j].1) {
            seen[j] = true;
            owner[j] = Some(i);
            return true;
        }
    }
    for j in 0..res.len() {
        if seen[j] || !pays(cost[i], res[j].1) {
            continue;
        }
        seen[j] = true;
        // 이미 쓰인 자원이면, 그 기호가 다른 자원으로 옮겨 갈 수 있을 때만 뺏는다
        let k = owner[j].expect("비어 있는 자원은 위에서 처리했다");
        if augment(k, cost, res, owner, seen) {
            owner[j] = Some(i);
            return true;
        }
    }
    false
}

/// 비용을 내지 못한 이유
#[derive(Debug, PartialEq, Eq)]
pub enum PayError {
    WrongCount { needed: usize, given: usize }, // 고른 자원 수가 기호 수와 다름
    Duplicated(CardId),                         // 같은 자원을 두 번 고름
    NotUsable(CardId),                          // 내 자원이 아니거나, 탭됐거나, 이번 턴에 깔린 다색 자원
    CannotPay,                                  // 색이 맞는 배정이 없음
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: ColorSet = ColorSet(1);
    const B: ColorSet = ColorSet(2);
    const G: ColorSet = ColorSet(4);
    const NONE: ColorSet = ColorSet(0);
    fn c(set: ColorSet) -> Symbol { Symbol::Color(set) }
    const ANY: Symbol = Symbol::NonColor;

    #[test]
    fn reduce_removes_matching_color_and_keeps_one() {
        let mut cost = vec![c(R), ANY];
        reduce_cost(&mut cost, R, 1);
        assert_eq!(cost, vec![ANY]);

        let mut single = vec![c(R)];
        reduce_cost(&mut single, R, 1);
        assert_eq!(single, vec![c(R)]); // 최소 1

        let mut no_red = vec![c(G), ANY];
        reduce_cost(&mut no_red, R, 1);
        assert_eq!(no_red, vec![c(G), ANY]); // 적 기호가 없으면 그대로

        let mut big = vec![c(R), c(R), c(R), ANY];
        reduce_cost(&mut big, R, 5);
        assert_eq!(big, vec![ANY]); // 적 기호는 다 줄고, 남은 1개는 NonColor

        let mut reds = vec![c(R), c(R)];
        reduce_cost(&mut reds, R, 5);
        assert_eq!(reds, vec![c(R)]); // 최소 1

        let mut empty: Vec<Symbol> = vec![];
        reduce_cost(&mut empty, R, 1);
        assert!(empty.is_empty());
    }

    #[test]
    fn reduce_prefers_pure_symbol() {
        let mut cost = vec![c(R | G), c(R), ANY];
        reduce_cost(&mut cost, R, 1);
        assert_eq!(cost, vec![c(R | G), ANY]);
    }

    #[test]
    fn matching_needs_backtracking() {
        // 녹3 + 3을 녹 2장, 녹/적 1장, 기타 3장으로 (시나리오 7)
        let cost = vec![c(G), c(G), c(G), ANY, ANY, ANY];
        let res = [(1, R | G), (2, R), (3, G), (4, NONE), (5, G), (6, B)];
        let paid = find_payment(&cost, &res).unwrap();
        let mut sorted = paid.clone();
        sorted.sort();
        assert_eq!(sorted, vec![1, 2, 3, 4, 5, 6]);
        // 녹 기호 자리에는 녹색을 낼 수 있는 자원만
        for &id in &paid[..3] {
            assert!([1, 3, 5].contains(&id));
        }
    }

    #[test]
    fn colorless_resource_pays_only_noncolor() {
        assert_eq!(find_payment(&[c(R)], &[(1, NONE)]), None);
        assert_eq!(find_payment(&[ANY], &[(1, NONE)]), Some(vec![1]));
    }

    #[test]
    fn auto_payment_keeps_flexible_resources() {
        // 아무 색 1을 낼 때 다색보다 무색을 쓴다
        assert_eq!(find_payment(&[ANY], &[(1, R | G), (2, NONE)]), Some(vec![2]));
        // 적 1 + 아무 색 1: 적 자리에 다색을 쓰지 않아도 된다
        let paid = find_payment(&[ANY, c(R)], &[(1, R | G), (2, R), (3, B)]).unwrap();
        assert_eq!(paid, vec![3, 2]);
    }

    // ---- 게임 안에서 ----

    use crate::card::{CardDb, CardDef, CostDef, Kind};
    use crate::engine::action::Action;
    use crate::player::{Deck, Zone};
    use std::path::Path;

    const MULTI: u16 = 401; // 테스트용 녹/적 다색 소환수

    fn db() -> CardDb {
        let dir = CardDb::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/card_db")).unwrap();
        let mut defs: Vec<CardDef> = dir.iter().map(|d| (**d).clone()).collect();
        defs.push(CardDef {
            id: MULTI, name: "녹적 다색".into(),
            cost: CostDef { fixed: vec![c(R | G)], per_x: vec![] },
            kind: Kind::Minion { attack: 2, health: 2 },
            keywords: vec![], abilities: vec![],
        });
        CardDb::from_defs(defs).unwrap()
    }

    /// 선공의 첫 턴. 선공 플레이어 번호도 돌려준다.
    fn playing() -> (GameState, PlayerId) {
        let deck = || Deck::new(1, vec![101, 102, 301, 901, MULTI].repeat(6));
        let mut g = GameState::new(db(), [deck(), deck()], 5).unwrap();
        g.start();
        g.apply(0, Action::Mulligan { replace: vec![] }).unwrap();
        g.apply(1, Action::Mulligan { replace: vec![] }).unwrap();
        let p = g.first_player();
        (g, p)
    }

    /// p의 덱에서 def 카드 하나를 찾아 이번 턴에 깔린 자원으로 만든다
    fn add_resource(g: &mut GameState, p: PlayerId, def: u16) -> CardId {
        let id = *g.players()[p as usize].library().cards().iter()
            .find(|&&id| g.card(id).unwrap().def.id == def).unwrap();
        g.move_card(id, Place::Mana).unwrap();
        let turn = g.turn();
        let card = g.card_mut(id).unwrap();
        card.face_down = true;
        card.entered_turn = turn;
        id
    }

    fn some_card(g: &GameState, p: PlayerId, def: u16) -> CardId {
        *g.players()[p as usize].library().cards().iter()
            .find(|&&id| g.card(id).unwrap().def.id == def).unwrap()
    }

    #[test]
    fn cost_of_applies_wizard_reduction_after_x() {
        let (g, p) = playing();
        // 적1 돌진: 적색 마법사여도 최소 1
        assert_eq!(g.cost_of(p, some_card(&g, p, 101), 0), vec![c(R)]);
        // 적X + 1, X=3 → 적3 + 1 → 감소 적1 → 적2 + 1 (시나리오 3)
        let mut cost = g.cost_of(p, some_card(&g, p, 102), 3);
        cost.sort_by_key(|s| matches!(s, Symbol::NonColor));
        assert_eq!(cost, vec![c(R), c(R), ANY]);
        // 녹3 + 3: 적 기호가 없으므로 그대로
        assert_eq!(g.cost_of(p, some_card(&g, p, 301), 0).len(), 6);
    }

    #[test]
    fn pay_taps_resources_and_emits() {
        let (mut g, p) = playing();
        let r1 = add_resource(&mut g, p, 101);
        let r2 = add_resource(&mut g, p, 102);
        g.take_events();

        let paid = g.pay(p, &[c(R), ANY], None).unwrap();
        assert_eq!(paid.len(), 2);
        assert!(g.card(r1).unwrap().tapped && g.card(r2).unwrap().tapped);
        assert_eq!(g.take_events(), vec![Event::ManaPaid { player: p, cards: paid }]);

        // 탭된 자원으로는 다시 낼 수 없고, 아무것도 바뀌지 않는다
        assert!(!g.can_pay(p, &[ANY]));
        assert_eq!(g.pay(p, &[ANY], None), Err(PayError::CannotPay));
        assert!(g.take_events().is_empty());
    }

    #[test]
    fn multicolor_resource_waits_a_turn() {
        let (mut g, p) = playing();
        let o = GameState::opponent(p);
        let multi = add_resource(&mut g, p, MULTI);
        let mono = add_resource(&mut g, p, 101);
        // 단색은 깐 턴에 바로, 다색은 안 됨
        assert_eq!(g.usable_resources(p), vec![mono]);

        g.apply(p, Action::EndTurn).unwrap();
        g.apply(o, Action::EndTurn).unwrap();
        assert_eq!(g.usable_resources(p), vec![multi, mono]);
    }

    #[test]
    fn chosen_resources_are_checked() {
        let (mut g, p) = playing();
        let o = GameState::opponent(p);
        let red = add_resource(&mut g, p, 101);
        let green = add_resource(&mut g, p, 301);
        let theirs = add_resource(&mut g, o, 101);

        assert_eq!(g.pay(p, &[c(R)], Some(&[red, green])),
                   Err(PayError::WrongCount { needed: 1, given: 2 }));
        assert_eq!(g.pay(p, &[c(R), ANY], Some(&[red, red])), Err(PayError::Duplicated(red)));
        assert_eq!(g.pay(p, &[c(R)], Some(&[theirs])), Err(PayError::NotUsable(theirs)));
        assert_eq!(g.pay(p, &[c(R)], Some(&[green])), Err(PayError::CannotPay));
        assert!(!g.card(red).unwrap().tapped && !g.card(green).unwrap().tapped);

        // 고른 대로 낸다: 아무 색 자리에 적색 자원
        assert_eq!(g.pay(p, &[ANY], Some(&[red])), Ok(vec![red]));
        assert!(g.card(red).unwrap().tapped && !g.card(green).unwrap().tapped);
    }

    #[test]
    fn not_enough_resources() {
        assert_eq!(find_payment(&[ANY, ANY], &[(1, R)]), None);
        assert_eq!(find_payment(&[c(R), c(R)], &[(1, R), (2, G)]), None);
        assert_eq!(find_payment(&[], &[]), Some(vec![]));
    }
}

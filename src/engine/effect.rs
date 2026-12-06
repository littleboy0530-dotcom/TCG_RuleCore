//! 효과 해석기: 카드 정의의 Effect를 읽어 게임 상태를 바꾼다.
//! 사용시 효과는 카드를 쓸 때 바로 처리하고, 그 도중에 생긴 트리거(파괴시 등)는
//! 큐에 넣었다가 지금 처리가 끝난 뒤 들어온 순서대로 처리한다.
use crate::card::{Ability, Amount, CardId, CompareOps, Condition, Effect, Filter, Kind, KindTag,
                  Side, Target, Trigger};
use crate::player::{Place, PlayerId, PlayerRef, Zone};

use super::{event::Event, game_state::GameState};

/// 능력 하나를 처리하는 데 필요한 상황
#[derive(Debug, Clone)]
pub struct Context {
    pub source: CardId,       // 능력의 주인
    pub controller: PlayerId, // PlayerRef::Me가 가리키는 플레이어
    pub x: u8,                // Amount::X
    pub targets: Vec<CardId>, // Chosen 대상들 (효과 안의 Chosen 순서대로)
}

/// 처리를 기다리는 트리거
#[derive(Debug, Clone)]
pub(crate) struct PendingTrigger {
    pub effect: Effect,
    pub ctx: Context,
}

/// 고른 대상이 잘못된 이유
#[derive(Debug, PartialEq, Eq)]
pub enum TargetError {
    WrongCount { needed: usize, given: usize }, // Chosen 수와 고른 대상 수가 다름
    Invalid(CardId),                            // 조건(Filter)에 맞지 않는 대상
    Unsupported,                                // 아직 처리할 수 없는 효과(Custom)가 있음
}

impl GameState {
    /// 카드의 사용시 능력들이 고를 대상(Chosen) 목록
    fn on_play_effects(&self, card: CardId) -> Vec<Effect> {
        self.card(card).expect("on_play_effects: 없는 카드").def.abilities.iter()
            .filter_map(|a| match a {
                Ability::Triggered { trigger: Trigger::OnPlay, effect } => Some(effect.clone()),
                _ => None,
            })
            .collect()
    }

    /// 카드를 쓰기 전에, 고른 대상이 사용시 효과의 Chosen 수와 조건에 맞는지 검사한다.
    pub(crate) fn check_targets(&self, player: PlayerId, card: CardId, targets: &[CardId]) -> Result<(), TargetError> {
        let mut filters = vec![];
        for effect in self.on_play_effects(card) {
            if has_custom(&effect) {
                return Err(TargetError::Unsupported);
            }
            chosen_filters(&effect, &mut filters);
        }
        if filters.len() != targets.len() {
            return Err(TargetError::WrongCount { needed: filters.len(), given: targets.len() });
        }
        for (filter, &t) in filters.iter().zip(targets) {
            if !self.matches(filter, player, t) {
                return Err(TargetError::Invalid(t));
            }
        }
        Ok(())
    }

    /// 카드의 사용시 효과를 처리하고, 그 사이에 생긴 트리거를 모두 처리한다.
    pub(crate) fn on_play(&mut self, player: PlayerId, card: CardId, x: u8, targets: &[CardId]) {
        let mut offset = 0;
        for effect in self.on_play_effects(card) {
            let mut filters = vec![];
            chosen_filters(&effect, &mut filters);
            let ctx = Context { source: card, controller: player, x,
                                targets: targets[offset..offset + filters.len()].to_vec() };
            offset += filters.len();
            let mut slot = 0;
            self.resolve(&effect, &ctx, &mut slot);
        }
        self.run_triggers();
    }

    /// 큐에 쌓인 트리거를 들어온 순서대로 처리한다. 처리 중 새로 생긴 트리거는 뒤에 붙는다.
    pub(crate) fn run_triggers(&mut self) {
        while let Some(t) = self.triggers.pop_front() {
            if self.result().is_some() {
                self.triggers.clear();
                return;
            }
            let mut slot = 0;
            self.resolve(&t.effect, &t.ctx, &mut slot);
        }
    }

    /// 파괴된 카드의 파괴시 능력을 큐에 넣는다. controller는 파괴되기 전의 조종자.
    pub(crate) fn queue_on_death(&mut self, card: CardId, controller: PlayerId) {
        let Some(c) = self.card(card) else { return };
        let effects: Vec<Effect> = c.def.abilities.iter().filter_map(|a| match a {
            Ability::Triggered { trigger: Trigger::OnDeath, effect } => Some(effect.clone()),
            _ => None,
        }).collect();
        for effect in effects {
            let ctx = Context { source: card, controller, x: 0, targets: vec![] };
            self.triggers.push_back(PendingTrigger { effect, ctx });
        }
    }

    /// 효과 하나를 처리한다. slot은 지금까지 쓴 Chosen 대상의 수.
    /// 게임이 끝나면 더 처리하지 않는다.
    fn resolve(&mut self, effect: &Effect, ctx: &Context, slot: &mut usize) {
        if self.result().is_some() {
            return;
        }
        match effect {
            Effect::Damage { target, amount } => {
                let n = self.amount(amount, ctx) as u16;
                for id in self.targets_of(target, ctx, slot) {
                    self.deal_damage(id, n);
                }
                self.check_deaths(ctx.controller);
            }
            Effect::Heal { target, amount } => {
                let n = self.amount(amount, ctx) as u16;
                for id in self.targets_of(target, ctx, slot) {
                    let c = self.card_mut(id).expect("대상은 게임에 있다");
                    let healed = c.damage.min(n);
                    c.damage -= healed;
                    if healed > 0 {
                        self.emit(Event::Healed { card: id, amount: healed });
                    }
                }
            }
            Effect::Buff { target, attack, health } => {
                let a = self.amount(attack, ctx) as i16;
                let h = self.amount(health, ctx) as i16;
                for id in self.targets_of(target, ctx, slot) {
                    self.card_mut(id).expect("대상은 게임에 있다").enchant.push(
                        crate::card::Enchant { until: None, buff: crate::card::Buff::StatBuff { attack: a, health: h } });
                    self.emit(Event::Buffed { card: id, attack: a, health: h });
                }
            }
            Effect::Draw { who, amount } => {
                let player = self.player_of(who, ctx);
                for _ in 0..self.amount(amount, ctx) {
                    if self.draw(player).is_err() {
                        return;
                    }
                }
            }
            Effect::Sequence(effects) => {
                for e in effects {
                    self.resolve(e, ctx, slot);
                }
            }
            Effect::Repeat { times, effect } => {
                // 같은 Chosen 대상을 매번 쓴다
                let start = *slot;
                for _ in 0..self.amount(times, ctx) {
                    *slot = start;
                    self.resolve(effect, ctx, slot);
                }
                *slot = start;
                skip_chosen(effect, slot);
            }
            Effect::If { condition, then, otherwise } => {
                // 고르지 않은 쪽의 Chosen 대상도 순서대로 건너뛴다
                if self.condition(condition, ctx) {
                    self.resolve(then, ctx, slot);
                    if let Some(o) = otherwise { skip_chosen(o, slot) }
                } else {
                    skip_chosen(then, slot);
                    if let Some(o) = otherwise { self.resolve(o, ctx, slot) }
                }
            }
            Effect::Custom(_) => {} // check_targets에서 막는다. 스크립트 등록부는 나중에
        }
    }

    /// 지금 이 효과가 영향을 줄 카드들. 죽었거나 사라진 대상은 빠진다.
    fn targets_of(&mut self, target: &Target, ctx: &Context, slot: &mut usize) -> Vec<CardId> {
        let alive = |g: &GameState, id: CardId| g.card(id).is_some_and(|c| !c.is_dead());
        match target {
            Target::This => [ctx.source].into_iter().filter(|&id| alive(self, id)).collect(),
            Target::Chosen(filter) => {
                let chosen = ctx.targets.get(*slot).copied();
                *slot += 1;
                // 고를 때 맞았어도 지금은 조건에서 벗어났을 수 있다 (죽음, 이동)
                chosen.filter(|&id| alive(self, id) && self.matches(filter, ctx.controller, id))
                      .into_iter().collect()
            }
            Target::Random(filter) => {
                let candidates: Vec<CardId> = self.candidates(filter, ctx.controller)
                    .into_iter().filter(|&id| alive(self, id)).collect();
                self.rng_choose(&candidates).into_iter().collect()
            }
            Target::All(filter) => self.candidates(filter, ctx.controller)
                .into_iter().filter(|&id| alive(self, id)).collect(),
        }
    }

    /// filter에 맞는 카드들 (me 기준으로 Mine/Enemy를 가린다)
    pub(crate) fn candidates(&self, filter: &Filter, me: PlayerId) -> Vec<CardId> {
        let mut result = vec![];
        for p in self.players() {
            for place in Place::list() {
                if filter.place.is_some_and(|f| f != place) {
                    continue;
                }
                let ids: Vec<CardId> = if place == Place::Field {
                    p.field().all().collect()
                } else {
                    p.zone(place).cards().to_vec()
                };
                result.extend(ids.into_iter().filter(|&id| self.matches(filter, me, id)));
            }
        }
        result
    }

    /// card가 filter에 맞는지 (me 기준)
    pub(crate) fn matches(&self, filter: &Filter, me: PlayerId, card: CardId) -> bool {
        let Some((zone_owner, place)) = self.find_card(card) else { return false };
        let Some(c) = self.card(card) else { return false };
        let side_ok = match filter.side {
            Side::Mine => zone_owner == me,
            Side::Enemy => zone_owner != me,
            Side::Any => true,
        };
        let tag = match c.def.kind {
            Kind::Minion { .. } => KindTag::Minion,
            Kind::Tool { .. } => KindTag::Tool,
            Kind::Spell { .. } => KindTag::Spell,
            Kind::Player(_) => KindTag::Player,
        };
        side_ok
            && filter.place.is_none_or(|p| p == place)
            && (filter.kind.is_empty() || filter.kind.contains(&tag))
            && filter.keyword.iter().all(|&k| c.has_keyword(k))
    }

    fn amount(&self, amount: &Amount, ctx: &Context) -> u32 {
        match amount {
            Amount::Fixed(n) => *n as u32,
            Amount::X => ctx.x as u32,
            Amount::Count(filter) => self.candidates(filter, ctx.controller).len() as u32,
            Amount::DeckSize(who) => self.players()[self.player_of(who, ctx) as usize].library().size() as u32,
            Amount::RemainMana(who) => self.usable_resources(self.player_of(who, ctx)).len() as u32,
        }
    }

    fn condition(&self, condition: &Condition, ctx: &Context) -> bool {
        match condition {
            Condition::Compare { left, op, right } => {
                let (l, r) = (self.amount(left, ctx), self.amount(right, ctx));
                match op {
                    CompareOps::Eq => l == r,
                    CompareOps::Ne => l != r,
                    CompareOps::Lt => l < r,
                    CompareOps::Le => l <= r,
                    CompareOps::Gt => l > r,
                    CompareOps::Ge => l >= r,
                }
            }
            Condition::Exist(filter) => !self.candidates(filter, ctx.controller).is_empty(),
            Condition::Not(c) => !self.condition(c, ctx),
        }
    }

    fn player_of(&self, who: &PlayerRef, ctx: &Context) -> PlayerId {
        match who {
            PlayerRef::Me => ctx.controller,
            PlayerRef::Opponent => Self::opponent(ctx.controller),
        }
    }
}

/// 효과 안의 Chosen 조건들을 처리 순서대로 모은다
fn chosen_filters(effect: &Effect, out: &mut Vec<Filter>) {
    let target = match effect {
        Effect::Damage { target, .. } | Effect::Heal { target, .. } | Effect::Buff { target, .. } => Some(target),
        _ => None,
    };
    if let Some(Target::Chosen(f)) = target {
        out.push(f.clone());
    }
    match effect {
        Effect::Sequence(es) => es.iter().for_each(|e| chosen_filters(e, out)),
        Effect::Repeat { effect, .. } => chosen_filters(effect, out),
        Effect::If { then, otherwise, .. } => {
            chosen_filters(then, out);
            if let Some(o) = otherwise { chosen_filters(o, out) }
        }
        _ => {}
    }
}

/// 처리하지 않는 효과의 Chosen 수만큼 slot을 넘긴다
fn skip_chosen(effect: &Effect, slot: &mut usize) {
    let mut filters = vec![];
    chosen_filters(effect, &mut filters);
    *slot += filters.len();
}

fn has_custom(effect: &Effect) -> bool {
    match effect {
        Effect::Custom(_) => true,
        Effect::Sequence(es) => es.iter().any(has_custom),
        Effect::Repeat { effect, .. } => has_custom(effect),
        Effect::If { then, otherwise, .. } => has_custom(then) || otherwise.as_deref().is_some_and(has_custom),
        _ => false,
    }
}

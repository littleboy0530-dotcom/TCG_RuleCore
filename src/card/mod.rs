use serde::{Deserialize, Serialize};
mod color;
mod cost;
mod ability;
mod db;

pub use color::*;
pub use cost::*;
pub use ability::*;
pub use db::*;
use std::rc::Rc;
use crate::player::{PlayerId, WizardDef};

///카드의 데이터 자체를 구별하기 위한 아이디
pub type DefId = u16;
///룰 엔진이 서로 다른 카드를 구별하기 위한 아이디
pub type CardId = u16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Kind{
    Spell{lasting: u8},//지속 턴 0이면 단발
    Minion{attack:u16, health:u16},//공격력, 체력
    Tool{durability: u16, attack: u16},//내구도, 공격력
    Player(WizardDef),//마법사 카드. 게임 중에는 플레이어의 전투 개체(hero)가 된다
}

impl Kind {
    pub fn tag(&self) -> KindTag{
        match self {
            Kind::Minion { attack: _, health: _ } => KindTag::Minion,
            Kind::Spell { lasting: _ } => KindTag::Spell,
            Kind::Tool { durability: _, attack: _ } => KindTag::Tool,
            Kind::Player(_) => KindTag::Player,
        }
    }

    pub fn as_wizard(&self) -> Option<&WizardDef> {
        match self {
            Kind::Player(w) => Some(w),
            _ => None,
        }
    }

    pub fn is_wizard(&self) -> bool {
        self.as_wizard().is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardDef{
    pub id: DefId,
    pub name: String,
    pub cost: CostDef,
    pub kind: Kind,
    pub keywords: Vec<Keyword>,
    pub abilities: Vec<Ability>,
}

impl CardDef {
    pub fn is_wizard(&self) -> bool {
        self.kind.is_wizard()
    }

    pub fn as_wizard(&self) -> Option<&WizardDef> {
        self.kind.as_wizard()
    }
}

/// 게임 중 카드 한 장의 상태.
/// def는 카드 데이터베이스에서 DefId로 한 번 찾아온 정의를 공유한다(읽기 전용).
/// 카드 번호가 필요하면 def.id를 쓴다.
pub struct CardInstance{
    pub id: CardId,
    pub def: Rc<CardDef>,
    pub owner: PlayerId,
    pub controller: PlayerId,

    pub damage: u16,//받은 피해
    pub enchant: Vec<Enchant>,//스탯 버프, 키워드 부여 등등
    pub entered_turn: u32,//들어온 턴
    pub attacked_this_turn: bool,//이번 턴에 공격했는지?

    pub tapped: bool,//탭 되어 있는지?
    pub face_down: bool,//뒤집어져 있는지?
}

impl CardInstance {
    /// 막 만들어진 카드. 피해, 버프, 상태는 모두 비어 있다.
    pub fn new(id: CardId, def: Rc<CardDef>, owner: PlayerId) -> Self {
        CardInstance {
            id, def, owner, controller: owner,
            damage: 0, enchant: vec![], entered_turn: 0,
            attacked_this_turn: false, tapped: false, face_down: false,
        }
    }

    /// 카드 상태를 막 만들어진 상태(new와 같음)로 되돌린다.
    /// 언제 초기화할지는 부르는 쪽(룰)이 정한다.
    pub fn reset(&mut self) {
        self.controller = self.owner;
        self.damage = 0;
        self.enchant.clear();
        self.entered_turn = 0;
        self.attacked_this_turn = false;
        self.tapped = false;
        self.face_down = false;
    }

    pub fn is_wizard(&self) -> bool {
        self.def.is_wizard()
    }

    /// 부여된 스탯 버프의 합 (공격력, 체력)
    fn stat_buff(&self) -> (i32, i32) {
        self.enchant.iter().fold((0, 0), |(a, h), e| match e.buff {
            Buff::StatBuff { attack, health } => (a + attack as i32, h + health as i32),
            _ => (a, h),
        })
    }

    /// 현재 공격력. 소환수는 카드 수치 + 버프, 도구는 도구의 공격력.
    /// 마법사 자신의 공격력은 0이다(마법사의 공격은 장착한 도구가 정한다).
    pub fn attack(&self) -> u16 {
        let base = match self.def.kind {
            Kind::Minion { attack, .. } | Kind::Tool { attack, .. } => attack as i32,
            _ => 0,
        };
        (base + self.stat_buff().0).max(0) as u16
    }

    /// 최대 체력. 소환수는 체력 + 버프, 마법사는 hp + 버프, 도구는 내구도. 주문은 0.
    pub fn max_health(&self) -> u16 {
        let base = match &self.def.kind {
            Kind::Minion { health, .. } => *health as i32,
            Kind::Player(w) => w.hp as i32,
            Kind::Tool { durability, .. } => *durability as i32,
            Kind::Spell { .. } => 0,
        };
        let buff = if matches!(self.def.kind, Kind::Tool { .. }) { 0 } else { self.stat_buff().1 };
        (base + buff).max(0) as u16
    }

    /// 현재 체력 (도구는 남은 내구도). 0 아래로는 내려가지 않는다.
    pub fn health(&self) -> u16 {
        self.max_health().saturating_sub(self.damage)
    }

    /// 체력(도구는 내구도)이 0 이하인지. 주문은 해당 없음.
    pub fn is_dead(&self) -> bool {
        !matches!(self.def.kind, Kind::Spell { .. }) && self.health() == 0
    }

    /// 카드에 적힌 키워드와 부여된 키워드
    pub fn has_keyword(&self, keyword: Keyword) -> bool {
        self.def.keywords.contains(&keyword)
            || self.enchant.iter().any(|e| matches!(e.buff, Buff::Keyword(k) if k == keyword))
    }
}

#[derive(Debug, Clone)]
pub struct Enchant{
    pub(crate) until: Option<u32>,//이 턴이 끝날 때 사라짐. None이면 영구
    pub(crate) buff: Buff,
}

#[derive(Debug, Clone)]
pub enum Buff{
    StatBuff{attack: i16, health: i16},
    Keyword(Keyword),
    Ability(Ability),//"파괴시 ~ 능력을 얻는다" 같은 능력 부여
}

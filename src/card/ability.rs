//! 능력: 트리거, 키워드, 효과, 효과의 수치
use serde::{Deserialize, Serialize};
use crate::player::{PlayerRef, Place};

pub type ScriptId = u16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Ability{
    Triggered{trigger: Trigger, effect: Effect},
    Static(Effect),//HACK: 나중에 별도의 타입이 필요함
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Effect{
    Damage{target:Target, amount:Amount},
    Heal{target:Target, amount:Amount},
    Buff{target:Target, attack:Amount, health:Amount},
    Draw{who:PlayerRef, amount:Amount},

    Sequence(Vec<Effect>),
    Repeat{times: Amount, effect:Box<Effect>},
    If{condition:Condition, then:Box<Effect>, otherwise: Option<Box<Effect>>},

    Custom(ScriptId),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Condition{
    Compare{left: Amount, op: CompareOps, right: Amount},
    Exist(Filter),//Filter에 맞는 것이 하나라도 있는가 (구역은 Filter.place)
    Not(Box<Condition>)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Target{
    This,
    Chosen(Filter),
    Random(Filter),
    All(Filter),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Amount{
    Fixed(u8),
    Count(Filter),
    DeckSize(PlayerRef),
    RemainMana(PlayerRef),
    X,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Filter{
    side: Side,
    kind: Vec<KindTag>,
    keyword: Vec<Keyword>,
    place: Option<Place>,
}

impl Filter {
    fn any() -> Filter {
        Filter { side: Side::Any, kind: vec![], keyword: vec![], place: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CompareOps{
    Eq,//equal 같음 (==)
    Ne,//not equal 같지 않음 (!=)
    Lt,//less than 더 작음 (<)
    Le,//less or equal 작거나 같음 (<=)
    Gt,//greater than 더 큼 (>)
    Ge,//greater or equal 크거나 같음 (>=)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Side{
    Mine,
    Enemy,
    Any,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum KindTag{
    Minion,
    Tool,
    Spell,
    Player,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Trigger{
    OnPlay,
    OnDeath,
    OnAttackThis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Keyword{
    Charge,
    Chant,
    Omen
}

use serde::{Deserialize, Serialize};
use crate::card::*;

/// 마법사 카드의 고유 데이터 (Kind::Player의 내용)
/// 이름과 패시브 능력은 CardDef의 name, abilities를 쓴다.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WizardDef {
    pub hp: u16,//최대 생명력
    pub deck_size: u16,//Deck.contents의 규정 장수
    pub deck_rule: Vec<DeckRule>,
    pub max_resources: Option<u8>,
    pub modifiers: Vec<Modifier>,
    pub exclusive_card: Vec<DefId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DeckRule{
    OnlyColors(ColorSet),
    MinEachColor {colors: Color, n: u8},
    EvenCostOnly,
    OddCostOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Modifier {
    CostReduction {colors: Color, amount: u8},
}
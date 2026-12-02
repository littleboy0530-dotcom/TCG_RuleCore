//! 비용: 마나 기호 (Symbol)와 카드에 적힌 비용 (CostDef)
//! 카드의 색은 비용의 유색 기호로 결정된다.
use serde::{Deserialize, Serialize};

use crate::card::color::ColorSet;

/// 마나 기호 하나
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Symbol{
    Color(ColorSet),//셋에 든 색 중 하나로 지불 (단색이면 비트 1개)
    NonColor,//아무 색
}

/// 카드에 적힌 비용
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostDef{
    pub fixed: Vec<Symbol>,//적X + 1 의 "+1"
    pub per_x: Vec<Symbol>,//X 하나당 내야 하는 기호 (적X → [Color{적}]), X가 없으면 비움
}

impl CostDef {
    /// X를 정해 실제로 낼 기호 목록으로 펼친다
    pub fn expand(&self, x: u8) -> Vec<Symbol> {
        let mut result = self.fixed.clone();
        for _ in 0..x {
            result.extend_from_slice(&self.per_x);
        }
        result
    }

    pub fn has_x(&self) -> bool {
        !self.per_x.is_empty()
    }

    pub fn to_colorset(&self) -> ColorSet {
        let mut result = ColorSet(0u8);

        for fixed_cost in &self.fixed{
            match fixed_cost {
                Symbol::Color(colorset) => result |= *colorset,
                _ => continue,
            }
        }

        for per_x_cost in &self.per_x{
            match per_x_cost {
                Symbol::Color(colorset) => result |= *colorset,
                _ => continue,
            }
        }

        result
    }
}

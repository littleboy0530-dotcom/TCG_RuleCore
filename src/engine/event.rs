use crate::player::PlayerId;
use crate::card::CardId;
use crate::engine::game_state::{GameResult, Phase};

/// 게임에서 일어난 일. apply/start가 일어난 순서대로 돌려준다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    TurnStarted { player: PlayerId, turn: u32 },
    TurnEnded { player: PlayerId },
    ResourcePlaced { player: PlayerId, card: CardId }, // 뒷면으로 깔림 (색만 공개)
    ManaPaid { player: PlayerId, cards: Vec<CardId> },  // 탭한 자원들
    CardPlayed { player: PlayerId, card: CardId, x: u8 },
    Attacked { attacker: CardId, target: CardId },
    Damaged { card: CardId, amount: u16 },
    Healed { card: CardId, amount: u16 },
    Buffed { card: CardId, attack: i16, health: i16 },
    Destroyed { card: CardId }, // 묘지로
    CardDrawn { player: PlayerId, card: CardId },
    CardBurned { player: PlayerId, card: CardId }, // 상대에게도 공개
    ShuffledIntoLibrary { player: PlayerId, count: usize },
    MulliganDone { player: PlayerId },
    GameEnded(GameResult),
    PhaseChanged(Phase), // 바뀐 뒤의 Phase
}
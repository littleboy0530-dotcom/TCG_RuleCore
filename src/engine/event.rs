use crate::player::PlayerId;
use crate::card::CardId;
use crate::engine::game_state::{GameResult, Phase};

/// 게임에서 일어난 일. apply/start가 일어난 순서대로 돌려준다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    CardDrawn { player: PlayerId, card: CardId },
    CardBurned { player: PlayerId, card: CardId }, // 상대에게도 공개
    ShuffledIntoLibrary { player: PlayerId, count: usize },
    MulliganDone { player: PlayerId },
    GameEnded(GameResult),
    PhaseChanged(Phase), // 바뀐 뒤의 Phase
}
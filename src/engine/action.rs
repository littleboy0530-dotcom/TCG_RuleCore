use crate::{card::CardId, engine::{game_state::GameResult, ops::MulliganError}};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Mulligan { replace: Vec<CardId> },
    // 3단계 이후 추가: EndTurn, PlayResource(CardId), Cast { card, x, targets }, Attack { .. }, Respond(..)
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActionError{
    GameOver(GameResult),
    UnmatchedPhase,
    UnmatchedPlayer,
    Mulligan(MulliganError),
}

impl From<MulliganError> for ActionError{
    fn from(value: MulliganError) -> Self {
        ActionError::Mulligan(value)
    }
}
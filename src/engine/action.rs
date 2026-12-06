use crate::{card::CardId, engine::{game_state::GameResult, ops::{MulliganError, ResourceError},
                                    play::{AttackError, CastError}}};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Mulligan { replace: Vec<CardId> },
    PlaceResource(CardId), // 손패 1장을 뒷면으로 자원존에
    EndTurn,
    /// 손패의 카드를 사용한다. pay: 탭할 자원 (None이면 엔진이 고름), targets: 효과의 Chosen 대상들
    Cast { card: CardId, x: u8, pay: Option<Vec<CardId>>, targets: Vec<CardId> },
    /// 내 소환수나 마법사(도구 장착)로 상대 소환수나 상대 마법사를 공격한다
    Attack { attacker: CardId, target: CardId },
    // 이후 추가: Respond(..) (전조, 차단)
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActionError{
    GameOver(GameResult),
    UnmatchedPhase,
    UnmatchedPlayer,
    Mulligan(MulliganError),
    Resource(ResourceError),
    Cast(CastError),
    Attack(AttackError),
}

impl From<CastError> for ActionError{
    fn from(value: CastError) -> Self {
        ActionError::Cast(value)
    }
}

impl From<AttackError> for ActionError{
    fn from(value: AttackError) -> Self {
        ActionError::Attack(value)
    }
}

impl From<MulliganError> for ActionError{
    fn from(value: MulliganError) -> Self {
        ActionError::Mulligan(value)
    }
}

impl From<ResourceError> for ActionError{
    fn from(value: ResourceError) -> Self {
        ActionError::Resource(value)
    }
}
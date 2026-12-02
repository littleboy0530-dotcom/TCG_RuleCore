//! 카드 데이터베이스: DefId → Rc<CardDef>
//! 게임 시작 시 card_db 폴더의 JSON(카드당 파일 하나)을 모두 읽어 만든다.
//! 만든 뒤에는 읽기 전용이다. CardInstance를 만들 때 get()으로 Rc를 받아 공유한다.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::{CardDef, DefId};

pub struct CardDb {
    cards: HashMap<DefId, Rc<CardDef>>,
}

#[derive(Debug)]
pub enum CardDbError {
    /// 폴더나 파일을 읽지 못함
    Io { path: PathBuf, source: std::io::Error },
    /// JSON 형식이 CardDef와 맞지 않음
    Parse { path: PathBuf, source: serde_json::Error },
    /// 같은 id를 가진 카드가 두 개 있음
    DuplicateId { id: DefId, path: PathBuf },
}

impl CardDb {
    /// 폴더 안의 모든 .json 파일을 읽는다. 하위 폴더는 보지 않는다.
    /// 파일 이름 순으로 읽으므로 에러가 나는 파일도 항상 같다.
    pub fn load_dir(dir: impl AsRef<Path>) -> Result<CardDb, CardDbError> {
        let dir = dir.as_ref();
        let io_err = |path: &Path| {
            let path = path.to_path_buf();
            move |source| CardDbError::Io { path, source }
        };

        let mut paths = Vec::new();
        for entry in fs::read_dir(dir).map_err(io_err(dir))? {
            let path = entry.map_err(io_err(dir))?.path();
            if path.is_file() && path.extension().is_some_and(|e| e == "json") {
                paths.push(path);
            }
        }
        paths.sort();

        let mut db = CardDb { cards: HashMap::new() };
        for path in paths {
            let text = fs::read_to_string(&path).map_err(io_err(&path))?;
            let def: CardDef = serde_json::from_str(&text)
                .map_err(|source| CardDbError::Parse { path: path.clone(), source })?;
            db.insert(def).map_err(|id| CardDbError::DuplicateId { id, path })?;
        }
        Ok(db)
    }

    /// 코드에서 직접 만든 카드들로 DB를 만든다. (테스트용)
    pub fn from_defs(defs: impl IntoIterator<Item = CardDef>) -> Result<CardDb, DefId> {
        let mut db = CardDb { cards: HashMap::new() };
        for def in defs {
            db.insert(def)?;
        }
        Ok(db)
    }

    fn insert(&mut self, def: CardDef) -> Result<(), DefId> {
        let id = def.id;
        if self.cards.contains_key(&id) {
            return Err(id);
        }
        self.cards.insert(id, Rc::new(def));
        Ok(())
    }

    /// id로 카드 정의를 찾는다. 돌려주는 Rc는 DB와 같은 정의를 가리킨다.
    pub fn get(&self, id: DefId) -> Option<Rc<CardDef>> {
        self.cards.get(&id).cloned()
    }

    pub fn contains(&self, id: DefId) -> bool {
        self.cards.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// 모든 카드 정의 (순서 없음)
    pub fn iter(&self) -> impl Iterator<Item = &Rc<CardDef>> {
        self.cards.values()
    }
}

impl fmt::Display for CardDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CardDbError::Io { path, source } => write!(f, "{}: 읽기 실패: {source}", path.display()),
            CardDbError::Parse { path, source } => write!(f, "{}: 형식 오류: {source}", path.display()),
            CardDbError::DuplicateId { id, path } => write!(f, "{}: 이미 있는 카드 id {id}", path.display()),
        }
    }
}

impl std::error::Error for CardDbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CardDbError::Io { source, .. } => Some(source),
            CardDbError::Parse { source, .. } => Some(source),
            CardDbError::DuplicateId { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{ColorSet, CostDef, Kind};

    fn card_db_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("card_db")
    }

    fn minion(id: DefId) -> CardDef {
        CardDef {
            id,
            name: format!("테스트 {id}"),
            cost: CostDef { fixed: vec![], per_x: vec![] },
            kind: Kind::Minion { attack: 1, health: 1 },
            keywords: vec![],
            abilities: vec![],
        }
    }

    #[test]
    fn loads_card_db_folder() {
        let db = CardDb::load_dir(card_db_dir()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(db.len(), 5);

        let wizard = db.get(1).unwrap();
        assert!(wizard.is_wizard());
        assert_eq!(wizard.name, "적색 마법사");

        let barrage = db.get(102).unwrap();
        assert!(barrage.cost.has_x());
        assert_eq!(barrage.cost.to_colorset(), ColorSet(1));

        assert_eq!(db.get(301).unwrap().cost.to_colorset(), ColorSet(4));
        assert_eq!(db.get(901).unwrap().cost.to_colorset(), ColorSet(0));
        assert!(db.get(999).is_none());
    }

    #[test]
    fn get_shares_one_def() {
        let db = CardDb::from_defs([minion(7)]).unwrap();
        let a = db.get(7).unwrap();
        let b = db.get(7).unwrap();
        assert!(Rc::ptr_eq(&a, &b));
    }

    #[test]
    fn rejects_duplicate_id() {
        assert_eq!(CardDb::from_defs([minion(7), minion(7)]).err(), Some(7));
    }

    #[test]
    fn missing_dir_is_io_error() {
        let err = CardDb::load_dir(card_db_dir().join("없는 폴더")).err().unwrap();
        assert!(matches!(err, CardDbError::Io { .. }));
    }
}

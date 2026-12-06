# TCG_core 설계

마법사 TCG의 규칙 엔진(Rust 라이브러리). 게임 규칙의 원본은 [마법사 TCG 룰북](https://claude.ai/artifact/RZEvjJgZjHsXQUzK9TAsc1)이고, 엔진 검증 시나리오는 [secenario.txt](secenario.txt)에 있다.

## 핵심 원칙: 카드는 데이터, 실행은 엔진

| 개념 | 비유 | 성질 | 타입 |
|---|---|---|---|
| 카드 정의 | 레시피 | 불변. 누가, 언제 쓸지 모른다. JSON으로 저장한다 | `CardDef`, `Effect`, `Condition`, `Amount`, `Filter` |
| 카드 상태 | 조리 중인 재료 | 게임 중에 바뀐다 | `CardInstance` |
| 실행 문맥 | 이번 요리의 상황 | 발동할 때마다 만든다 (시전자, X, 이벤트) | `Context` (예정) |
| 해석기 | 요리사 | 레시피를 읽어 게임 상태를 바꾼다 | `resolve` (예정) |

- **카드 정의에는 게임 중에만 존재하는 값(`PlayerId`, `CardId`)을 넣지 않는다.** 플레이어는 `PlayerRef::Me`/`Opponent`처럼 상대적으로 가리키고, `resolve`할 때 `Context.controller`로 실제 ID로 바꾼다.
- 효과는 트레이트 객체나 클로저가 아니라 **enum**으로 표현한다. JSON 저장, 내용 검사(카드 텍스트 생성, AI), 새 변형 추가 시 컴파일러 검사가 가능하기 때문이다.
- 효과는 **작은 조각의 조합**으로 만든다. 대상(`Target`/`Filter`)과 수치(`Amount`)를 늘리면 모든 효과와 조건이 함께 강해진다.

## 디렉터리 구조

```
src/
├── lib.rs
├── card/            카드 정의와 카드를 이루는 요소
│   ├── mod.rs       CardDef, CardInstance, Kind, Enchant, Buff, ID 타입, 다시 내보내기
│   ├── color.rs     Color, ColorSet, 집합 연산자
│   ├── cost.rs      Symbol, CostDef
│   ├── ability.rs   Ability, Effect, Condition, Target, Amount, Filter, Trigger, Keyword ...
│   └── db.rs        CardDb (card_db 폴더를 읽는 로더)
├── card_db/         카드 데이터 (카드당 JSON 파일 하나, 파일명 앞에 id)
├── engine/          게임 진행
│   ├── mod.rs
│   ├── game_state.rs GameState, 카드 저장소, 게임 시작(new), 입력 처리(apply), Rng
│   ├── ops.rs       드로우, 장착, 멀리건, 턴 진행(start_turn, place_resource, end_turn)
│   ├── payment.rs   비용 계산(cost_of), 쓸 수 있는 자원, 지불 매칭(find_payment), 탭(pay)
│   ├── action.rs    Action, ActionError
│   ├── event.rs     Event
│   ├── play.rs      카드 사용(cast), 전투(attack), 피해와 파괴(deal_damage, check_deaths, destroy)
│   └── effect.rs    효과 해석기(resolve), Context, 대상(Filter) 판정, 트리거 큐
├── player/          플레이어와 구역
│   ├── mod.rs       Player, PlayerId, PlayerRef, Place, 다시 내보내기
│   ├── wizard.rs    WizardDef (Kind::Player의 내용), DeckRule, Modifier
│   ├── deck.rs      Deck (덱 목록, DefId), 덱 코드 인코딩/디코딩
│   ├── library.rs   Library (게임 중 덱 더미, CardId)
│   ├── hand.rs      Hand
│   ├── field.rs     Field
│   ├── mana.rs      Mana (자원존)
│   └── graveyard.rs Graveyard
└── docs/
    ├── Design.md    이 문서
    └── secenario.txt
```

`card/mod.rs`와 `player/mod.rs`는 하위 모듈을 `pub use`로 다시 내보낸다. 다른 모듈은 `crate::card::ColorSet`, `crate::player::PlayerRef`처럼 상위 경로로 접근한다.

## card: 카드

### color.rs: 색

- `Color`: 다섯 색 (적, 청, 녹, 황, 자).
- `ColorSet`: 색의 집합. `u8` 비트셋이다.
  - 항상 유색만 표현한다. 빈 셋(`from_empty()`)은 무색이다.
  - `|`(`BitOr`, `BitOrAssign`)는 합집합, `&`(`BitAnd`)는 교집합이다. `+`는 비용 표기에서 마나 개수를 더한다는 뜻이라 쓰지 않는다.

### cost.rs: 비용

- `Symbol`: 마나 기호 하나.
  - `Color(ColorSet)`: 셋에 든 색 중 하나로 지불한다. 단색 기호는 비트가 하나뿐인 셋이다.
  - `NonColor`: 아무 색으로나 지불한다.
- `CostDef`: 카드에 적힌 비용.
  - `fixed`: 고정 기호 목록 (`적X + 1`의 `+1`).
  - `per_x`: X 하나당 내야 하는 기호 목록. X가 없으면 비운다.
  - `expand(x)`: X를 정해 실제로 낼 기호 목록을 만든다.
  - `has_x()`: X 비용 카드인지.
  - `to_colorset()`: 카드의 색을 구한다.

### mod.rs: 카드 정의와 상태

- `CardDef`: 카드 정의 (불변). `id`, `name`, `cost`, `kind`, `keywords`, `abilities`.
  - 카드의 색은 필드로 두지 않고 `cost.to_colorset()`으로 구한다.
- `Kind`: 카드 타입과 타입별 수치. `Spell { lasting }`, `Minion { attack, health }`, `Tool { durability, attack }`, `Player(WizardDef)`(마법사 카드).
  - `tag()`로 수치 없는 이름표 `KindTag`를 얻는다. `KindTag`를 `Kind`에서 계산하므로 둘이 어긋나지 않는다.
  - `is_wizard()`: 마법사 카드인지. `CardDef`와 `CardInstance`에도 같은 이름의 메서드가 있다.
- `CardInstance`: 게임 중 카드 한 장의 상태 (가변).
  - `def: Rc<CardDef>`: 카드 정의를 공유하는 읽기 전용 포인터다.
    - 인스턴스를 만들 때 카드 데이터베이스에서 `DefId`로 **한 번** 찾아와 들고 있는다. 그 뒤로는 데이터베이스 없이 `CardInstance` 하나로 현재 상태를 계산할 수 있다.
    - 같은 카드가 여러 장이어도 정의는 메모리에 하나뿐이고 포인터만 복사된다.
    - 데이터베이스가 정의의 유일한 원본이고 `DefId`는 원본을 찾는 열쇠다. 카드 번호가 필요하면 `def.id`를 쓴다. 게임 상태를 저장할 때도 `def.id`만 기록하고, 불러올 때 다시 찾는다.
    - 스레드를 쓰게 되면 `Arc`로 바꾼다.
  - `owner`(덱 주인), `controller`(지금 조종하는 사람)
  - `damage`(받은 피해, 도구는 깎인 내구도), `enchant`(부여된 효과 목록)
  - `entered_turn`(소환 턴 공격 금지, 다색 자원 첫 턴 제약), `attacked_this_turn`
  - `tapped`, `face_down`(자원존, 전조)
  - 현재 공격력과 체력은 저장하지 않는다. `def`의 기본값 + `enchant`의 버프 − `damage`로 계산한다. 그래야 기간이 끝난 버프를 항목째 지울 수 있다.
  - 현재 상태를 계산하는 함수(`health`, `max_health`, `attack`, `keywords`, `can_attack`, `is_dead` 등)는 `impl CardInstance`에 모은다(예정). 별도의 뷰 타입이나 `Entity` 트레이트는 두지 않는다.
- `Enchant { until, buff }`: 부여된 것 하나와 끝나는 턴(`None`이면 영구).
- `Buff`: `StatBuff { attack, health }`(`i16`, 디버프 가능), `Keyword(Keyword)`(키워드 부여), `Ability(Ability)`(능력 부여, 예: "파괴시 ~를 얻는다").
- ID 타입: `DefId = u16`(카드 정의), `CardId = u16`(게임 중 카드 한 장, 토큰 포함).

### ability.rs: 능력

```
Ability ── Triggered { trigger, effect }
        └─ Static(Effect)                 (임시, 별도 타입 예정)

Effect ── 기본 동작: Damage / Heal / Buff { target, amount... }, Draw { who: PlayerRef, amount }
       ├─ 조합:     Sequence(Vec<Effect>), Repeat { times, effect }, If { condition, then, otherwise }
       └─ 탈출구:   Custom(ScriptId)

Target ── This / Chosen(Filter) / Random(Filter) / All(Filter)

Condition ── Compare { left: Amount, op: CompareOps, right: Amount }
          ├─ Exist(Filter)
          └─ Not(Box<Condition>)

Amount ── Fixed(n) / X / Count(Filter) / DeckSize(PlayerRef) / RemainMana(PlayerRef)
```

- **`Effect`**: 효과 하나. 재귀적으로 조합한다. `Effect` 안에 `Effect`를 직접 넣으면 크기가 무한해지므로 `Box`로 감싼다(`Vec`은 이미 힙 포인터라 그대로 쓴다).
  - 효과가 여러 개면 `Sequence`로 묶는다. 그래서 `Ability`는 `Effect` 하나만 갖는다.
  - 데이터로 표현하기 어려운 카드는 `Custom(ScriptId)`로 Rust 함수를 가리킨다. 엔진에 `ScriptId → 함수` 등록부를 둔다.
- **`Filter`**: 대상을 고르는 기준. `side`(`Mine`/`Enemy`/`Any`), `place`(구역), `kind`(`KindTag` 목록), `keyword`(키워드 목록). `Target`, `Condition::Exist`, `Amount::Count`가 모두 같은 `Filter`를 쓴다.
- **`Condition`**: 예/아니요 질문. `Filter`가 "어떤 것들인가"라면 `Condition`은 "그런가"다. `Effect::If`의 분기와, 나중에 트리거의 발동 조건에 쓴다.
  - `CompareOps`: `Eq`(==), `Ne`(!=), `Lt`(<), `Le`(<=), `Gt`(>), `Ge`(>=).
- **`Amount`**: 수치. `X`는 시전할 때 정한 값, `Count(Filter)`는 조건에 맞는 것의 수다.
- **`KindTag`**: 수치 없는 대상 종류. `Minion`, `Tool`, `Spell`, `Player`(전투 중인 마법사). 종족 같은 세부 분류가 생기면 `KindTag`가 아니라 `Filter`의 별도 필드로 둔다.
- **`Trigger`**: 능력이 발동하는 시점. `OnPlay`(사용시), `OnDeath`(파괴시), `OnAttackThis`(이 대상이 공격받을 때).
- **`Keyword`**: 카드의 태그 (`Charge` 돌진, `Chant` 영창, `Omen` 전조). 돌진처럼 태그만으로 동작하는 것도 있고, 영창과 전조처럼 실제 데이터(패턴, 발동 조건)가 `Trigger`에 따로 있어야 하는 것도 있다. 후자의 `Keyword`는 UI 표시와 검색용이다.

### db.rs: 카드 데이터베이스

- `CardDb`: `DefId → Rc<CardDef>` 표. 모든 카드 정의의 원본이며, 만든 뒤에는 읽기 전용이다.
  - `CardDb::load_dir(dir)`: 폴더 안의 `.json` 파일을 파일 이름 순으로 모두 읽는다. 하위 폴더는 보지 않는다.
  - `CardDb::from_defs(defs)`: 코드에서 만든 카드로 DB를 만든다 (테스트용).
  - `get(id) -> Option<Rc<CardDef>>`: `CardInstance`를 만들 때 쓴다. 같은 카드의 인스턴스는 모두 같은 정의를 공유한다.
  - 에러(`CardDbError`): `Io`(읽기 실패), `Parse`(JSON 형식 오류), `DuplicateId`(같은 id가 두 번). 모두 파일 경로를 담는다.
- **JSON 형식:** `serde` 기본 형식(externally tagged)이다.
  - 값 없는 변형은 문자열 (`"OnPlay"`, `"NonColor"`), 값 있는 변형은 객체 (`{"Fixed": 3}`, `{"Minion": {"attack": 1, "health": 1}}`).
  - `ColorSet`은 비트값 숫자다: 1=적, 2=청, 4=녹, 8=황, 16=자.
  - `Option`은 `null` 또는 값, `Box`는 투명하다.
- `serde` 파생(`Serialize`, `Deserialize`)은 **정의 타입에만** 붙인다 (`CardDef`, `Kind`, `CostDef`, `Symbol`, `Color`, `ColorSet`, ability.rs의 타입들, `WizardDef`, `DeckRule`, `Modifier`, `PlayerRef`, `Place`). 게임 중 상태(`CardInstance`, 구역)는 저장 방식이 정해질 때까지 붙이지 않는다.

## player: 플레이어와 구역

- `Player`: 좌석. `id`와 구역들(`field`, `library`, `hand`, `mana`, `graveyard`). 모든 구역은 `CardId`만 갖고, 실제 카드는 `GameState.cards`에 있다.
- `Field { hero, tool, contents }`: 전투 구역. **마법사(`hero`)도 필드에 있는 것으로 본다.** `hero`는 항상 1장, `tool`은 마법사가 장착한 도구(없으면 `None`), `contents`는 소환수 등 칸을 차지하는 카드. `Field::all()`은 hero, tool, `contents` 순서로 돌려준다. `Zone::cards()`/`size()`는 칸 계산용이라 hero와 tool을 뺀다. 그래서 `place: Field` 필터는 마법사도 포함하고, 마법사를 빼려면 `kind`에서 `Player`를 빼면 된다.
- `PlayerId = u16`: 게임 중 플레이어(좌석) ID.
- `PlayerRef`: 카드 데이터가 플레이어를 가리키는 방법. `Me`, `Opponent`.
- `Place`: 구역. `Field`, `Library`(덱 더미), `Hand`, `Mana`(자원존), `Graveyard`.
- `WizardDef`: 마법사 카드의 고유 데이터. `Kind::Player`의 내용이다.
  - `hp`(최대 생명력), `deck_size`(`contents`의 규정 장수), `deck_rule`, `max_resources`(자원존 상한), `modifiers`(패시브 수정자), `exclusive_card`(전용 카드).
  - 이름과 패시브 능력은 `CardDef`의 `name`, `abilities`를 쓴다.

### 덱 (deck.rs)

**덱 목록과 덱 더미는 다르다.** 판별 기준: `DefId`가 들어 있으면 메타, `CardId`가 들어 있으면 게임 중.

| | 덱 목록 `Deck` (메타) | 덱 더미 `Library` (게임 중) |
|---|---|---|
| 현실에서는 | 제출한 덱 리스트 | 테이블 위에 엎어 둔 카드 뭉치 |
| 내용 | `wizard: DefId`, `contents: Vec<DefId>` | 섞인 `Vec<CardId>` (마지막이 맨 위) |
| 게임 중 변화 | 없음 | 뽑고 섞으며 바뀜 |
| 쓰는 곳 | 덱 빌딩, 덱 코드, 덱 검증, 게임 시작 | 드로우, 덱 서치, `Place::Library` 필터 |

`Deck`은 `GameState::new`에서만 쓰고 `Player`에는 보관하지 않는다. 마법사 정보는 `hero`의 `def`에서 읽는다.

- `Deck { wizard, contents }`: 마법사 카드 1장과, 실제로 섞어서 뽑는 카드들.
  - 룰북대로 마법사는 덱에 반드시 1장 있지만 섞여 들어가지 않는다.
  - 덱 장수는 `contents.len()`, 규정 장수는 마법사 카드의 `deck_size`다.
  - 덱 검증(예정): `wizard`가 `Kind::Player`인지, `contents`에 `Kind::Player`가 없는지, 장수와 `deck_rule`을 지키는지.
- **덱 코드:** `Deck::to_code()` / `Deck::from_code()`. 첫 번째 ID가 마법사, 나머지가 `contents`다.
  - `DefId`(16비트) 3개를 48비트 블록 하나로 묶어, 6비트씩 Base64 글자 8개로 쓴다.
  - 마지막 블록이 3개를 못 채우면 빈 칸을 0으로 채우고, 빈 칸 수만큼 끝에 `=`를 붙인다. 따라서 `DefId` 0도 정상 ID로 쓸 수 있다.
  - 순서를 보존한다. 예: `[1, 2, 3]` → `AAEAAgAD`, `[1]` → `AAEAAAAA==`.
  - 에러(`DeckCodeError`): `InvalidLength`, `InvalidChar`, `InvalidPadding`, `MissingWizard`(빈 코드).

## 마법사를 카드처럼

"플레이어"를 두 가지로 나눈다.

| | 무엇인가 | 카드처럼 동작? |
|---|---|---|
| **좌석** (`Player`) | 손패, 덱, 자원존, 묘지를 가진 참가자. 턴을 진행하고 선택을 내린다 | 아니요 |
| **마법사 개체** (`Field.hero`) | 필드에서 싸우는 마법사. 체력, 피해, 버프, 장착 도구를 가진다 | 예. `CardInstance` 하나 |

```
Deck { wizard: DefId, contents: Vec<DefId> }
        │ 게임 시작
        ▼
Player(좌석) { field: Field { hero: CardId ──▶ CardInstance { def: wizard, damage, enchant, ... }
                           , contents: 소환수, 도구 }
             , library: contents를 CardInstance로 만들어 셔플 (Vec<CardId>)
             , hand, mana, graveyard }
```

- 게임을 시작할 때 `deck.wizard`로 `CardInstance`를 만들어 `Field::new(hero)`로 필드에 놓는다. 피해, 회복, 버프, 대상 선택은 소환수와 같은 코드로 처리한다.
- 최대 생명력은 `hero`의 `def`가 가리키는 마법사 카드(`Kind::Player(WizardDef).hp`)에서 읽는다. 체력의 원본은 마법사 카드 한 곳뿐이다.
- 효과에서 "나/상대"는 좌석(`PlayerRef`)으로, 피해 대상은 개체(`Target`의 `KindTag::Player`)로 가리킨다.
- 마법사 개체만 다르게 동작하는 곳(예정, `impl CardInstance`의 계산 함수에서 `Kind`로 가른다):

| 상황 | 소환수 | 마법사 |
|---|---|---|
| 체력이 0 이하 | 파괴 → 묘지, 파괴시 발동 | 그 플레이어 패배 |
| 공격 가능 여부 | 소환 턴 금지(돌진 제외), 공격력 > 0 | 도구를 장착했고 공격력 > 0 |
| 공격력의 원천 | 카드 수치 | 장착한 도구 |
| 손으로 되돌리기, 파괴 효과 | 대상이 됨 | 대상이 아님 (`Filter.kind`로 제외) |
| 필드 칸 수 | 차지함 | 필드에 있지만 칸을 차지하지 않음 (`Field.hero` 고정 자리) |

## engine: 게임 상태 (game_state.rs)

```rust
pub struct GameState {
    db: Rc<CardDb>,                       // 토큰 생성, 정의 조회
    next_id: CardId,                      // 다음에 발급할 CardId. 한 게임 안에서 재사용하지 않는다
    cards: HashMap<CardId, CardInstance>, // 게임의 모든 카드 (마법사 포함)
    players: [Player; 2],                 // PlayerId = 배열 인덱스
    active_player: PlayerId,
    turn: u32,
    rng: Rng,
}
```

- **`DefId`와 `CardId`:** `DefId`는 카드 종류(메타, JSON의 `id`), `CardId`는 이번 게임의 실물 한 장이다. 같은 카드 3장은 `DefId` 하나, `CardId` 셋이다.
- **카드 저장소:** 실제 카드(버프, 피해, 상태)는 `cards`에만 있고 구역은 `CardId` 목록이다. 효과, 이벤트, 트리거가 카드를 ID 하나로 가리키고, 어느 구역에 있든 같은 방식으로 찾아 고칠 수 있다. 구역 이동은 `move_card` 한 곳을 거쳐 `cards`와 구역이 어긋나지 않게 한다.
- **계층:** 카드 효과, 턴 진행 → 행동(`draw`, `summon`, `destroy` 등, 그 행동만의 규칙과 이벤트) → `move_card`(이동) → 구역(`Zone`). 위층은 바로 아래층만 부른다.
- **`Zone` 트레잇 (`player/zone.rs`, `pub(crate)`):** 구역은 `cards()`, `cards_mut()`만 구현하고 `contains`, `size`, `is_empty`, `is_full`(`capacity()` 기준), `push`, `remove`는 기본 구현을 쓴다. `Player::zone(place)` / `zone_mut(place)`가 `&dyn Zone`을 돌려준다.
  - `Field`는 `contains`만 덮어써 마법사도 찾는다. `cards()`, `size()`는 마법사를 빼므로 필드 칸 수에 쓰고, "필드의 모든 카드"는 `Field::all()`을 쓴다.
- **`find_card(id) -> Option<(PlayerId, Place)>`:** 두 플레이어의 구역을 차례로 뒤진다. 마법사는 `Place::Field`로 찾힌다.
- **`move_card(id, to) -> Result<(), MoveError>`:**
  1. 검사: 미발급 ID(`UnreleasedCardId`), 구역에 없음(`CardNotExist`), 마법사(`CannotMoveHero`), 도착 구역이 가득 참(`ZoneFull`).
  2. 출발 구역에서 빼고 **카드 주인의** 도착 구역에 넣는다. 카드 상태(피해, 버프 등)는 건드리지 않는다.
- **`CardInstance::reset()`:** 카드 상태를 막 만들어진 상태로 되돌린다. 언제 초기화하는지는 룰이 정하며, 이동한다고 자동으로 초기화하지 않는다.
- **`GameState::new(db, [Deck; 2], seed) -> Result<GameState, SetupError>`:**
  1. 플레이어마다 `deck.wizard`가 DB에 있고 마법사 카드인지 확인한다.
  2. 마법사를 `spawn`해 `Field::new(hero)`로 필드에 놓는다.
  3. `contents`를 모두 `spawn`해 섞은 뒤 `Library`로 만든다.
  - `spawn(def_id, owner)`: `CardInstance::new`로 카드를 만들어 `cards`에 넣고 새 `CardId`를 돌려준다. 토큰 생성에도 같은 방식을 쓴다.
  - 에러(`SetupError`): `UnknownCard(DefId)`(DB에 없음), `NotWizard(DefId)`(`wizard` 자리에 마법사가 아님).
- **`Rng`:** 시드 고정 xorshift64 (`<<13, >>7, <<17`). 같은 시드면 셔플과 무작위 결과가 같아 시나리오를 재현할 수 있다. 시드 0은 다른 상수로 바꾼다. `below(n)`, `choose`, `choose_mut`, `shuffle`(Fisher–Yates)을 제공한다.

## 비용과 색 규칙

- **마나의 종류는 다섯 색뿐이다.** "무색 마나"라는 종류는 없다.
- **지불 규칙:**
  - 유색 자원은 자기 색이 든 `Color` 기호나 `NonColor` 기호를 지불한다.
  - 다색 자원은 지닌 색 중 하나로 위와 같이 지불한다.
  - 무색 자원은 `NonColor` 기호만 지불한다.
- **카드의 색은 비용에서 결정된다.** `fixed`와 `per_x`의 모든 `Color` 기호를 합집합한 것이다.
  - `녹3 + 3` → 녹색 카드, `Color{녹, 적}` 기호가 있으면 → 녹/적 다색 카드, 유색 기호가 없으면 → 무색 카드.
  - 색은 실제로 낸 비용이 아니라 `CostDef`로 판정한다. 비용 감소로 0이 되어도 색은 바뀌지 않는다.

## 실행 흐름 (예정)

### 시전

1. X를 고른다 (X 비용 카드만).
2. `CostDef::expand(x)`로 확정 비용(`Vec<Symbol>`)을 만든다.
3. 마법사 패시브와 일회성 수정자로 비용 감소를 적용한다.
4. 자원존으로 지불할 수 있는지 판정한다 (백트래킹).
5. 지불하고 `Context`를 만들어 효과를 처리한다.

X를 먼저 정한 뒤 감소를 적용한다. 적색 마법사가 `적X + 1` 주문을 X=3으로 시전하면 `적2 + 1`만 내고 효과는 3번 발동한다(시나리오 3). 지불 판정은 X를 모르고 확정된 기호 목록만 받는다.

### 능력 처리: 발동 → Context → (대기) → resolve

```rust
pub struct Context {
    pub source: CardId,       // 능력의 주인
    pub controller: PlayerId, // PlayerRef::Me가 가리킬 플레이어
    pub x: u8,                // Amount::X
    // 예정: event (트리거를 일으킨 이벤트: 죽은 카드, 공격자 등)
}

fn resolve(effect: &Effect, ctx: &Context, game: &mut GameState);
```

| 발동 방식 | `Context`를 만드는 곳 | 담기는 값 |
|---|---|---|
| 주문 시전 / 사용시 | 시전 처리 | 시전자, 이 카드, X, 고른 대상 |
| 트리거 (파괴시 등) | 이벤트를 처리하다 트리거를 찾은 곳 | 능력의 주인, 이벤트 정보 |
| 전조 | 상대 행동 → 발동 여부 질문 → 지불 이후 | 전조 주인, 상대의 행동 |

- `resolve`는 `Effect`를 재귀적으로 `match`한다. 예: `Repeat`는 `times`를 계산해 안쪽 효과로 `resolve`를 반복 호출한다.
- 대상은 `resolve` 시점의 게임 상태에서 고른다. 그래서 반복 중에 죽은 소환수는 다음 반복의 후보에서 저절로 빠진다(시나리오 3).
- 상대가 응답할 수 있으면(전조, 청색 차단) `(Effect, Context)`를 이벤트 큐에 넣고 응답이 끝난 뒤 `resolve`한다. 차단되면 버린다.
- 효과가 다른 트리거를 일으키면(예: 피해로 죽어 파괴시 발동) 새 `Context`를 큐에 넣고, 지금 효과가 끝난 뒤 처리한다.

## 룰 결정

- **체력 지불은 피해가 아니다.** 자색 등의 "체력 지불"은 생명력을 잃는 것이다. "피해를 받을 때" 트리거, 피해 감소, 피해 이벤트가 반응하지 않는다. 엔진에서는 피해(`damage`)와 생명력 잃기를 다른 경로로 처리한다 (시나리오 9).
- **"무작위 적"은 상대 마법사를 포함한다.** `Filter { side: Enemy, kind: [Minion, Player], place: Field }`.
  - "무작위 적 소환수"는 상대 소환수 중에서만 고른다: `kind: [Minion]`.
  - 마법사가 필드에 있는 것으로 보기 때문에(`Field.hero`) 두 경우 모두 `kind`만 바꾸면 된다.
- **마법사 수치는 마법사마다 다르다.** `WizardDef.hp`와 `deck_size`는 카드마다 정하고, 기본값은 둘 다 30이다.
- **덱 장수는 마법사의 `deck_size`와 정확히 같아야 한다.** 다르면 게임을 시작하지 않는다(`SetupError::UnmatchedDeckSize`). 그래서 시작 손패를 받다가 덱이 모자라는 일은 없다.
- **자원존의 카드 정보는 `CardInstance`에 있다.** 깐 턴은 `entered_turn`, 사용 여부는 `tapped`다. 깐 순서(영창 패턴)는 `Mana`의 `Vec<CardId>` 순서다.
- **마법사는 되돌리기, 파괴 효과의 대상이 아니고, 필드 칸도 차지하지 않는다.** 그래서 `move_card`는 마법사를 옮기지 않는다(`CannotMoveHero`).
- **도구는 필드 칸을 차지하지 않는다.** 도구를 장착한 상태에서 다시 장착하면 기존 도구는 묘지로 간다(`GameState::equip`).
- **구역 상한:** 필드 5장(마법사, 도구 제외), 손패 10장, 자원존은 마법사의 `max_resources`(없으면 10장), 덱 더미 128장, 묘지 512장. 망각은 상한이 없다.
- **카드가 이동하면 주인의 구역으로 간다.** 상대가 조종하던 내 카드가 파괴되면 내 묘지로 간다.
- **빈 덱에서 뽑으려 하면 그 플레이어가 패배한다.**
- **드로우:** 턴 시작에 2장을 뽑는다. 선공은 첫 턴에만 1장을 뽑는다.
- **선후공은 시드 RNG로 무작위로 정한다.**
- **시작 손패는 양쪽 모두 5장이고, 멀리건은 1회, 선택 교체다.** 멀리건 뒤 첫 턴 드로우는 선공 1장, 후공 2장(평소대로)이다. 바꿀 카드를 고르면 그 장수만큼 새로 뽑는데, 바꾼 카드는 멀리건 동안 다시 뽑히지 않는다(새로 뽑은 뒤 덱에 넣고 섞는다). 아무 카드도 바꾸지 않아도 멀리건을 마친 것으로 본다. 멀리건은 양쪽이 동시에(순서 없이) 하고, 양쪽이 모두 마치면 바로 선공의 첫 턴이 시작된다.
- **턴 순서:** 턴 시작(내 자원존 재생, 내 필드 카드의 공격 기록 초기화) → 드로우 → 자원 배치(선택) → 카드 사용·공격 → 턴 종료. `turn`은 양쪽 턴을 합쳐 세며 선공의 첫 턴이 1이다.
- **자원 배치:** 턴마다 손패 1장을 뒷면으로 자원존에 깔 수 있고, 건너뛸 수 있다. 카드를 사용하기 전에만 깔 수 있다(`GameState.can_place_resource`). 자원존이 가득 차면 깔 수 없다.
- **처음 깔린 턴에 쓸 수 없는 제약은 다색 자원에만 있다.** 단색, 무색 자원은 깐 턴에 바로 탭할 수 있다.
- **비용 감소는 비용을 기호 1개 아래로 줄이지 않는다.** 원래 비용이 1개 이상이면 감소 뒤에도 최소 1개가 남는다(시나리오 2의 적1 돌진은 적색 마법사여도 적1을 낸다).
- **색 감소(예: 적색 마법사의 "적색 1만큼 감소")는 그 색이 든 `Color` 기호만 줄인다.** 해당 기호가 없으면 감소하지 않는다. `NonColor` 기호는 줄이지 않는다.
- **지불할 자원은 플레이어가 고를 수도, 엔진에 맡길 수도 있다.** 목록을 보내면 그 조합으로 낼 수 있는지 검사하고, 보내지 않으면 엔진이 지불 가능한 조합을 찾는다.
  - 엔진이 고를 때는 무색 → 단색 → 다색 자원 순으로 써서 쓸모가 많은 자원을 남긴다(구현 선택, 룰 아님).
  - 감소할 기호가 단색 적과 다색(녹/적) 둘 다 있으면 단색 기호를 먼저 줄인다(구현 선택. 다르게 원하면 바꾼다).
- **카드 사용(`cast`):** 내 턴에 손패의 카드를 X와 대상(Chosen)을 정해 쓴다. 검사(손에 있음, 필드 칸, X 허용, 대상, 지불)를 모두 통과해야 지불하고 옮긴다. 실패하면 아무것도 바뀌지 않는다.
  - 소환수는 필드로 가고 `entered_turn`이 기록된다. 도구는 내 마법사에게 장착된다. 주문은 효과를 처리한 뒤 묘지로 간다.
  - 지속 주문(`lasting > 0`)은 아직 쓸 수 없다(`CastError::Unsupported`). 위치 규칙이 정해지면 추가한다.
- **전투:** 내 소환수나 도구를 장착한 내 마법사가 상대 소환수나 상대 마법사를 공격한다. 각각 턴에 1번.
  - 소환된 턴의 소환수는 돌진이 없으면 공격할 수 없다. 공격력 0이면 공격할 수 없다.
  - 공격자와 방어 소환수는 동시에 서로의 공격력만큼 피해를 준다(하스스톤처럼). 마법사가 소환수를 공격하면 마법사도 반격을 받는다.
  - 공격하거나 카드를 쓰면 그 턴에는 자원을 깔 수 없다.
- **도구의 내구도는 도구의 능력을 발동할 때마다 1 준다.** 마법사의 직접 공격도 도구의 능력이다. 내구도는 `damage`로 센다.
- **양쪽 마법사가 함께 쓰러지면 그 일을 일으킨 플레이어가 진다.** 한쪽만 쓰러지면 즉시 상대가 이긴다(효과 도중이어도 그 자리에서 끝난다).
- **확인 필요 (구현에서 임시로 정한 것):**
  - 공격받은 마법사는 반격하지 않는다(하스스톤과 같음).
  - 내구도가 0이 된 도구는 파괴되어 묘지로 간다.
  - 파괴되어 묘지로 간 카드는 상태(피해, 버프, 기록)가 초기화된다.
  - 동시에 파괴된 카드들의 파괴시 능력은 필드 순서(0번 플레이어 먼저)로 큐에 들어간다.
  - 트리거(파괴시)는 지금 처리 중인 효과가 끝난 뒤 들어온 순서대로 처리한다.
  - `Repeat` 안의 `Chosen`은 매번 같은 대상이다. 고른 대상이 처리 시점에 죽었거나 조건에서 벗어나면 그 대상에 대한 효과는 무시된다.
  - 사용시 효과에 `Chosen`이 있으면 대상을 반드시 골라야 한다(고를 수 있는 대상이 없으면 쓸 수 없다).
  - 파괴시 효과의 `Chosen`은 고를 방법이 없어 무시된다.
  - `Filter.place`가 `None`이면 모든 구역을 본다.
- **손패 상한은 10장이다.** 가득 찬 상태에서 뽑은 카드는 망각된다. 망각된 카드는 상대에게도 공개된다.
- **카드가 게임에서 빠지는 방식은 세 가지다.**
  - **묘지** (`Place::Graveyard`): 파괴된 카드와 사용한 주문.
  - **망각** (`Place::Oblivion`): 버린 카드, 손패 초과로 뽑은 카드. 따로 모아 두며, 자색 등 특정 능력으로만 되돌릴 수 있다.
  - **영멸**: 어떤 경우에도 돌아오지 않는다. 구역이 아니며, 엔진도 기억하지 않는다(`cards` 저장소에서 지운다). `CardId`는 재사용하지 않으므로 지난 이벤트가 엉뚱한 카드를 가리키지 않는다.

## 미해결 사항

- **`Ability::Static`**: 오라, 비용 수정 같은 상시 효과는 "있는 동안 적용"이라 한 번 실행하는 `Effect`와 성격이 달라서 별도 타입이 필요하다.
- **트리거 조건**: 전조("상대 소환수가 직접 공격을 선언했다면")를 위해 `Ability::Triggered`에 `condition: Option<Condition>`과, 상대 행동에 반응하는 `Trigger`가 필요하다(시나리오 4).
- **영창 패턴**: `Trigger::Chant { pattern, extra }` 같은 전용 형태로 둔다(시나리오 10).
- **트리거 큐**: 효과가 일으킨 트리거를 처리할 `VecDeque` (7단계).
- **망각과 영멸**: 손패 초과 공개 이벤트(`Event::CardBurned`)의 형태. 어떤 효과가 망각이고 어떤 효과가 영멸인지(예: 자색 주문이 제외한 자원 5장).

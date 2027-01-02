# 에린 수첩 v0.5.0 · Windows Rust 설계와 구현 범위

승인된 설계 · 대상 Windows 10/11 x64 · 배포물 `erin-notebook.exe`

[실행 및 빌드 안내](windows-rust/README.md) · [Windows CI](.github/workflows/build-windows.yml)

Rust 앱은 SQLite에 재고·골드 이력, 공식 제작·가공 목록과 레시피 편집값, 물물교환·골드 상점과 사용 기록, 마지막 거래소 시세, 공식 확률 및 캐릭터별 실측 기록을 저장한다. **재고 관리**, **레시피 관리**, **가공 계산기**, **조달 관리**, **확률·통계**는 같은 DB를 사용한다. 계산 결과와 진행 중인 가공 작업은 따로 저장하지 않는다.

## 1. Windows 명세와 확인 범위

확인한 `capabilities`에는 31개 명령의 이름·설명·출력 예시가 있었다. 묶음에서 인수 없는 조회 8개를 선택할 수 있다. 제외한 23개 중 거래소 조회 2개는 품목을 지정해 별도로 요청한다. 실제 목록은 연결된 CLI 버전에 따라 달라질 수 있다.

v0.3.0은 사용자가 실제 Windows 게임 환경에서 확인했다. v0.4.0 거래소 연동은 공식 명세에 맞춘 모의 응답을 사용해 검증한다.

| 조회 명령 | 출력 예시의 구조 | 앱의 처리 |
|---|---|---|
| `get_items` | 품목 배열. `DisplayName`, `Count`, `Location`, `Category`, `CategoryDisplayName`, `IsLocked` | 위치·이름별 수량을 합산해 재고 저장. 잠긴 품목 포함 |
| `get_currencies` | 재화 배열. `DisplayName`, `Amount` | 캐릭터별 골드만 저장 |
| `get_inventory` | 현재·최대 가방 무게 객체 | 접속 캐릭터의 가방 무게 표시. `AsDecimal` 필드 우선 |
| `get_my_info` | `RealmName`, `Level`, `LivingSkills` 등 캐릭터 정보 객체 | 새 저장 대상의 빈 서버 칸에 `RealmName` 채우기 |
| `get_gatherable_items` | `items` 배열에 `DisplayName`, `ToolOk` | 묶음에서 현재 채집 대상과 도구 상태 확인 |
| `get_craftable_items` | `craftingUnlocked`, `items` 배열과 항목별 `Ingredients` | 제작 목록, 1회 산출량·전체 투입 재료, 성공률 저장 |
| `get_alterable_items` | `items` 배열과 항목별 `MissingIngredients` | 가공 목록, 1회 산출량과 수집 당시 부족 재료 저장 |
| `get_altering_works` | `completedCount`, `works` 배열에 시설·상태·`RemainingSeconds` 등 | 가공 현황에서 시설별 대기·진행 중·완료 표시 |
| `get_market_prices` | `Results`의 `Query`, `Matched` 및 `Rows`에 `DisplayName`, `InStock`, `MinUnitPrice` | 거래소 이름 검색, 규격별 매물 유무와 최저가 캐시 |
| `get_market_price_detail` | 품목 규격, `MinAskUnitPrice`와 `PriceTiers`의 `UnitPrice`, `Count` | 선택한 항목의 최저 세 가격대까지 수량별 소계 계산 |

명세에 나온 거래소 시세는 데카 단위이며 조회 조건이 필요하다. 현재 명세로는 NPC별 구매 완료 여부, 채집 시도 수, 물물교환 조건, 골드 상점 가격·일일 및 주간 한도, 가공의 전체 투입량·기본 시간, 공식 드랍 확률과 시도별 결과를 확인할 수 없다. 작업의 남은 시간을 1회 가공 시간으로 사용하지 않는다.

## 2. 연결 경로와 로컬 API

[Windows 자동 연결 확인](WINDOWS_CLI_CHECK.txt) · [CLI 실행](windows-rust/src/cli/process.rs) · [상태와 명령 캐시](windows-rust/src/cli.rs) · [조회 형식 식별](windows-rust/src/cli/plan.rs) · [선택 가능한 명령](windows-rust/src/cli/catalog.rs) · [묶음 생성](windows-rust/src/cli/bundle.rs)

- 공식 CLI 프로세스를 셸 없이 실행한다. 각 비ASCII 인수는 UTF-8 바이트를 표준 Base64로 인코딩한 후 `base64:`를 붙인다. 콘솔 창을 띄우지 않는다.
- 최대 12초, 최대 32 MiB의 UTF-8 JSON을 읽는다. stdout에 유효한 JSON이 없으면 `%LOCALAPPDATA%\MabinogiMobileCLI\last-response.json`에 한해 이전보다 새롭고 명령 실행 시간에 수정되었는지 확인한다. CLI 호출은 앱에서 직렬화한다.
- 상태 0은 연결, 5는 미연결이다. 원인 필드가 명시적일 때에만 게임과 옵션 상태를 구분한다. 4는 명세 재조회 및 한 번의 재시도를 수행한다.

### 재고와 마스터 데이터 저장 경로

[Windows 응답 변환](windows-rust/src/cli/windows.rs) · [골드 테이블](windows-rust/migrations/003_gold.sql) · [제작·가공 저장](windows-rust/src/master.rs)

- **재고 동기화**는 앱에서 지정한 계정 별칭·서버·캐릭터를 사용한다. `get_my_info`의 `Title`에서 캐릭터 이름을 추정하지 않는다. 기존 프로필을 선택한 상태에서는 그 대상으로 바로 저장하므로 게임 캐릭터를 변경하면 먼저 저장 대상을 확인한다.
- 명세의 설명에 따라 `get_items`에 필터와 인수를 보내지 않으면 세 위치의 소모품·음식·재료 전체가 반환된다고 가정한다. 명세상 장비·의상·펫은 범위 밖이다. `inventory`는 가방, `character_storage`는 개인보관함, `account_storage`는 공용보관함이다.
- 비어 있지 않은 정상 전체 목록으로 판정하면 세 위치의 스냅샷을 함께 갱신한다. 그 안에 항목이 없는 위치는 빈 위치로 기록한다. 전체가 빈 배열, 필터·부분 응답 표시, 다음 페이지 표시, 미지원 위치, 잘못된 수량은 저장을 중단한다. 별도 완료 표시가 없는 응답의 실제 완결성은 게임 화면과 대조해야 한다.
- `get_currencies`에서 이름이 골드 또는 Gold인 행이 하나이고 `Amount`가 유효하면 같은 실행에 잔액을 저장한다. 골드만 확인되지 않으면 재고는 저장하며 이전 잔액과 시각을 유지한다. 수동 입력과 CLI는 재고 검증·트랜잭션을 공유한다. 기존 DB에는 [CLI 출처 변경](windows-rust/migrations/002_cli_source.sql)과 골드·마스터 테이블을 적용한다.
- **재고 관리 → 마스터 데이터 1회 수집** 또는 **레시피 관리 → 공식 목록 수집**으로 저장된 목록을 열고 창 안의 수집 버튼으로 제작·가공을 조회한다. 두 명령 모두 필터 본문을 생략해 현재 보이는 전체 목록을 요청한다. 각 분류에서 응답에 나온 항목만 교체한다. 미해금, 빈 목록, 형식 오류, 조회 실패 시 해당 분류는 보존한다. 정상인 다른 분류는 갱신할 수 있다.
- 제작은 `DisplayName`과 선택적인 `Variant`, `Craftable`, `ProducedPerCraft`, `Ingredients`를 저장한다. 재료에는 이름과 `Required`, `Owned`가 있다. `SuccessRate`와 `CriticalSuccessRate`는 제공된 경우에만 0~100 범위로 기록한다. 가공은 `DisplayName`, `Alterable`, `ProducedPerWork`와 제공된 `MissingIngredients`를 기록한다. 부족 목록이 생략된 항목에 이전 부족분을 남기지 않는다. 두 분류 모두 명세에 있는 `Reason` 코드만 남기고 알 수 없는 필드는 버린다.

~~~mermaid
flowchart LR
    G[공식 CLI] -->|status + capabilities| C[연결 상태와 명령 캐시]
    C --> B[재고 동기화]
    C --> D[CLI 묶음 받기]
    C --> M[제작·가공 수집]
    C -->|품목 지정| Q[데카 시세 및 상세 수량]
    Q --> X[SQLite 시세 캐시]
    X --> J[조달 방법 비교]
    A --> O[SQLite 교환·상점 목록과 사용 기록]
    O --> J
    H -->|부족 수량| J
    C --> L[가공 현황·서버명·무게 개별 조회]
    M -->|분류별 검증과 병합| T[SQLite 마스터 목록]
    T --> K[계산용 레시피]
    A[직접 편집·표 붙여넣기] --> P[SQLite 레시피 편집값]
    P --> K
    K --> H[다단계 가공 계산]
    D -->|선택한 명령의 권한과 명세 재확인| E[원본 명세와 조회 응답 JSON 다운로드]
    B -->|저장 대상 지정| R[재고와 골드 조회]
    R --> V[위치와 수량 검증]
    F[파일 가져오기 또는 POST /api/sync] --> V
    V --> S[SQLite 스냅샷]
    S --> U[재고 화면과 CSV]
    S -->|선택 캐릭터의 확인된 재고| H
~~~

### 개별 조회와 저장 범위

서버명, 무게, 가공 현황은 각각 하나의 조회 명령을 실행한다. 재고 동기화는 기존처럼 `get_items`와 지원되는 경우 `get_currencies`만 요청한다. 부가 조회 세 가지는 같은 CLI 직렬 실행 규칙을 따르며 실패해도 재고 저장의 성공 여부에 영향을 주지 않는다.

- 서버명은 신규 저장 대상의 빈 입력란에만 채운다. 서버 조회가 진행되는 동안 사용자가 입력한 값도 덮어쓰지 않는다. 계정과 캐릭터는 자동 선택하지 않는다. 지정한 서버명은 재고 동기화 시 프로필에 저장한다.
- 무게는 `CurrentInventoryWeightAsDecimal`과 `MaxInventoryWeightAsDecimal`이 모두 없을 때만 기본 필드 쌍을 사용한다. 두 단위를 섞지 않는다. 현재 무게가 최대 무게를 초과해도 그대로 반환한다.
- 작업 행의 `State`, `IsCompleted`, `RemainingSeconds`를 대조한다. 완료는 남은 시간이 0이어야 하며 상태가 대기 또는 진행 중이면 남은 시간만 보고 완료 처리하지 않는다. `completedCount`가 제공되면 실제 완료 행 수와 비교한다. 완료된 작업의 수령은 게임에서 직접 진행한다.

### CLI 묶음 다운로드

1. Windows 명세에는 `readOnly`가 없다. 앱은 검토한 8개 `Command`의 정확한 이름, `Description`의 조회 설명, `OutputExample`의 주요 필드를 함께 확인한다. 변경 권한, 필수 인수, 중복 이름, 허용 목록 밖 명령은 제외한다. `BodyExample`은 인수로 사용하지 않는다. 다른 형식의 명세에는 기존 조회 권한·인수·지원 주제 검사를 적용한다.
2. 목록의 기본값은 전체 선택이다. 브라우저는 **cli-bundle.json 받기**를 누를 때 목록 버전 `revision`과 선택한 `ids`만 전송한다. 서버는 먼저 캐시와 비교하고, 연결 및 명세를 재확인한 뒤 실행 전에 다시 검증한다. 버전 불일치, 중복 ID, 허용되지 않은 ID는 HTTP 422로 거부한다. 빈 배열을 보내면 개별 조회를 생략한다.
3. 서버는 선택한 명령을 직렬로 실행한다. 종료 코드 4이면 명세와 선택 항목이 일치할 때만 한 번 재시도한다. 재확인에 실패하거나 연결이 끊기면 남은 명령을 건너뛰고 사유를 남긴다.
4. 브라우저로 내려받는 `cli-bundle.json`에는 `capabilities` 원본 명세, `selected` 명령명, `results`의 명령별 성공 여부·원본 JSON 응답·오류, `skipped`의 미실행 명령과 사유가 담긴다. 묶음 다운로드는 재고와 마스터 DB를 변경하지 않는다. 원본에는 계정·캐릭터 식별값, 토큰, 세션 정보, 실제 수량 등이 포함될 수 있다. 공유용 사본에서 민감한 값을 제거한다.

### 재고 입력 형식

[앱 입력 JSON Schema](examples/sync.schema.json)와 [가상 재고 예시](examples/sync.json)는 재고 저장용이다. 명령 명세나 조회 결과 묶음을 이 입력으로 사용하지 않는다.

~~~json
{
  "account": "계정 별칭",
  "server": "서버명",
  "character": "캐릭터명",
  "source": "mcp",
  "request_id": "example-001",
  "captured_at": "2027-01-01T12:00:00+09:00",
  "locations": {
    "bag": {"complete": true, "items": [{"name": "가상 철광석", "qty": 10}]},
    "personal": {"complete": false, "error": "조회 미완료"}
  }
}
~~~

이 예시는 가방 전체 목록만 교체하고 개인보관함의 실패를 기록한다. 공용보관함은 생략했으므로 유지한다. `complete: true`와 `items: []`를 함께 보냈을 때만 명시적으로 빈 목록으로 처리한다. 위치가 없는 합계는 분배하지 않는다. 재고 페이지를 모두 가져오지 못했다면 해당 위치를 완료로 보내지 않는다.

| API | 용도 |
|---|---|
| `GET /api/cli/status` · `POST /api/cli/check` | 캐시 상태 확인 및 `{}`로 즉시 재확인. `inventory_ready`, `profile_required`, `master_ready`, `works_ready`, `realm_ready`, `weight_ready`, `market_ready`, `market_detail_ready` 포함 |
| `GET /api/cli/capabilities` | 현재 연결된 공식 CLI의 원본 명세. **명세 파일 받기**에서 `cli-capabilities.json`으로 저장 |
| `GET /api/cli/overview` | 명세 버전 `revision`, 주제별 `groups`와 명령 ID·이름, 제외 수 `skipped_count` |
| `POST /api/cli/bundle` | 본문에 `revision`과 `ids` 배열을 전송해 `cli-bundle.json` 다운로드. DB 변경 없음 |
| `POST /api/cli/realm` | 본문 `{}`. `server` 문자열만 반환 |
| `POST /api/cli/weight` | 본문 `{}`. 현재 무게 `current`와 최대 무게 `max`를 수치로 반환 |
| `POST /api/cli/works` | 본문 `{}`. `completed_count`와 `works` 배열 반환. 각 행에 `facility`, `name`, `completed`, `state`, `remaining_sec` 포함 |
| `POST /api/sync/cli` · `POST /api/sync/direct` | `profile_required`가 참이면 본문에 `account`, `server`, `character` 문자열만 전송. 기존 자동 식별 형식은 `{}` 사용 |
| `GET /api/master` | 저장한 `craft`, `alter` 각각에 `count`, `updated_at`, `items` 반환 |
| `POST /api/master/sync` | 본문 `{}`로 지원되는 제작·가공 목록 조회 후 저장. 결과에 `warnings` 추가 |
| `GET /api/session` | 캐릭터 목록, 최신 실행 번호, 직접 연결 사용 가능 여부 |
| `POST /api/sync/preview` · `POST /api/sync/csv` | JSON 검사 또는 CSV·TSV 파싱, 저장 전 미리보기 |
| `POST /api/sync` | AI 도구나 화면에서 전달한 JSON 저장. `character_id`, `run_id`, `status` 반환 |
| `POST /api/mcp/tools` | 설정한 MCP에서 모든 페이지의 도구 목록 및 제공된 스키마 수집 |
| `POST /api/shutdown` | JSON 객체 `{}`로 종료 요청, 진행 중인 요청 처리 후 서버 종료 |
| `POST /api/mcp/sync` | 기존 MCP 설정 전용 호환 경로. 자동 연결에서는 사용하지 않음 |
| `GET /api/inventory` · `GET /api/history` | 캐릭터 및 시점별 조회, 실행 이력. 재고 응답에 `gold`, `gold_at` 포함 |
| `GET /api/inventory.csv` | 선택한 캐릭터의 재고와 위치별 조회 시각·출처·상태 내보내기 |

- 루프백 `127.0.0.1`에서 먼저 8000번으로 바인딩하고 사용 중이면 운영체제에 빈 포트를 요청한다. 실제 기본 주소는 데이터 폴더의 `endpoint.txt`에서 확인한다. 허용된 Host와 브라우저 Origin을 확인하고, 쓰기는 JSON만 받는다. 브라우저 외부 도구는 같은 Windows에서 직접 전송할 수 있다. 다른 PC와의 이동은 파일로 처리한다.
- 재고 입력에서 형식에 맞지 않는 수량, 음수, 알 수 없는 위치는 거부한다. 같은 `request_id`와 같은 내용의 재시도는 기존 결과를 돌려준다. 내용이 다르면 충돌로 거부한다. 한 번의 저장은 트랜잭션 하나로 처리한다.
- 성공한 위치만 최신값에 반영한다. 응답은 요청 위치 기준 `ok`, `partial`, `failed`를 구분한다. 이전 정상값을 표시하면 시각과 경고를 붙인다. 미조회 위치가 있으면 확인분 소계만 제공한다.

### 레시피와 가공 계산 API

[레시피 저장](windows-rust/src/recipes.rs) · [항목 검증](windows-rust/src/recipes/model.rs) · [CSV·TSV 처리](windows-rust/src/recipes/table.rs) · [가공 계산](windows-rust/src/planner.rs)

| API | 본문과 결과 |
|---|---|
| `GET /api/recipes` | 최신 공식 목록과 편집값을 합친 `recipes` 배열을 반환한다. |
| `POST /api/recipes/save` | 레시피 객체 하나를 받는다. 새 항목은 `id`를 생략하고 수정은 조회한 `id`를 포함한다. 저장 후 전체 목록을 반환한다. |
| `POST /api/recipes/remove` | `{"id":"조회한 ID"}`로 직접 등록한 레시피를 삭제하거나 공식 항목의 편집값을 제거한다. 공식 원본은 유지한다. |
| `POST /api/recipes/import` | `text`에 CSV·TSV 문자열을 넣는다. `apply:false`이면 바뀔 레시피만 미리 보고 `apply:true`이면 한 트랜잭션으로 저장한 뒤 전체 목록을 받는다. |
| `POST /api/plan` | 목표 레시피와 수량, 선택한 재고 및 시설 조건으로 계산한다. 계산은 DB와 게임을 변경하지 않는다. |

아래는 `POST /api/recipes/save`의 가상 예시다.

~~~json
{
  "kind": "alter", "name": "가상 주괴", "yield_qty": 2,
  "inputs": [{"name": "가상 원목", "qty": 3}],
  "facility": "가상 용광로", "seconds": 120,
  "levels": [{"level": 2, "reduction_sec": 10}, {"level": 3, "reduction_sec": 20}]
}
~~~

- `kind`는 `alter` 또는 `craft`다. 종류·산출물·변형 조합이 유일하다. `variant`는 표시 문자열이며 `variant_type`은 `none`, `text`, `number`를 구분한다. 공식 항목은 이 조합을 수정할 수 없다. 응답의 `official`과 `edited`는 공식 원본과 사용자 보완 여부를 나타낸다.
- 1회 산출량과 재료 수량은 1~1조 사이 정수다. 한 레시피에서 재료명 중복은 허용하지 않는다. `seconds:null`은 시간 미정, `0`은 즉시 완료다. 한 시설의 현재 레벨 이하에서 가장 높은 한 단계의 단축량만 기본 시간에서 뺀다.
- 표의 열은 `종류,산출물,산출량,재료명,재료량,시설,기본시간(초),레벨별단축(초),변형`이다. 종류와 산출물은 필수이며 새 항목은 산출량도 필요하다. 재료마다 한 행을 쓴다. 빈칸은 기존 값을 유지한다. 한 행이라도 재료를 지정하면 그 레시피의 재료 전체를 표의 목록으로 교체한다. 단축 시간은 `2:10|3:20` 형식이다.
- 제작은 공식 `Ingredients[].Required`를 사용한다. 마스터 수집 당시의 `Owned`로 재고를 덮어쓰지 않는다. 가공은 공식 `MissingIngredients`를 투입량에서 제외한다. 가공 레시피의 투입 재료는 직접 등록해야 한다.

`POST /api/plan`의 요청 예시다. 레시피 ID와 캐릭터 ID는 각각 `/api/recipes`와 `/api/session`에서 조회한 값으로 바꾼다.

~~~json
{
  "recipe_id": "조회한 레시피 ID", "qty": 5, "character_id": 1,
  "mode": "slots", "slots": 2, "shared_slots": false,
  "levels": {"가상 용광로": 2}, "facility_slots": {"가상 용광로": 2}, "choices": {}
}
~~~

| 요청 필드 | 계산 규칙 |
|---|---|
| `recipe_id` 또는 `name` | 목표 레시피 ID와 부족 품목명 중 하나를 지정한다. 이름으로 조달 비교를 요청한 경우에는 목표 품목의 재고를 다시 차감하지 않고 하위 투입 재료의 재고만 차감한다. |
| `qty` | 필수. 1~1조의 정수로 입력한다. ID 지정 시 목표 보유 수량, 이름 지정 시 추가 필요량이다. |
| `character_id` | 생략하면 보유량 0으로 계산하고 경고한다. 지정하면 가방·개인·공용의 최신 확인분을 이름별로 합산한다. |
| `choices` | 하위 산출물 이름과 레시피 ID를 연결한다. 여러 후보가 있고 선택을 생략하면 투입 재료가 있는 항목을 우선하고 경고한다. |
| `levels` | 시설명별 레벨 1~100. 기본값은 1 |
| `mode` | `serial`은 전체 한 작업씩 처리하는 기본값이다. `facility`는 시설별 한 작업씩 병렬 처리하고 `slots`는 사용자 지정 슬롯을 사용한다. |
| `slots`, `facility_slots`, `shared_slots` | 슬롯 수는 1~64, 기본값은 2다. 시설별 기본 슬롯 수에 개별 설정을 우선 적용한다. `shared_slots:true`이면 모든 시설이 `slots`개를 공유하고 시설별 설정은 쓰지 않는다. |

1. 하위 가공을 따라가며 순환을 검사한다. 같은 재료의 수요는 모든 상위 작업에서 합친 뒤 재고를 한 번 차감한다. 부족량을 1회 산출량으로 나눠 올림한 횟수만큼 하위 재료 수요를 만든다. 이름이 같은 재고는 다른 변형까지 합산하며 경고를 반환한다.
2. `raw`에는 레시피가 없는 부족 재료가, `used_stock`에는 사용한 재고가 들어간다. 각 행은 `name`, `needed`, `used`, `missing`을 포함한다. 레시피에 투입 재료가 비어 있으면 `blocked`에 따로 표시하고 그 아래 수요를 추정하지 않는다.
3. `steps`는 아래 단계부터 작업 순서를 보여 준다. `batches`는 횟수, `produced`와 `extra`는 총산출량과 초과량, `unit_sec`은 단축 후 1회 시간이다. 각 상위 작업은 필요한 모든 하위 작업이 끝난 뒤 시작한다. 독립된 작업은 모드에 따라 동시에 시작할 수 있다. 시설 미입력 항목은 모두 같은 미지정 시설에 배정한다.
4. `work_sec`은 누적 작업 시간, `elapsed_sec`은 선택한 모드의 경과 시간이다. `times`는 세 모드를 함께 비교하고 단계별 `start_sec`과 `end_sec`은 선택한 모드를 따른다. 필요한 재료나 시간이 미정이면 총시간과 단계별 시작·종료 시각은 `null`이다. 확인한 시간 합계는 `known_work_sec`, 안내는 `warnings`로 제공한다.
5. 계산은 재료 확보 후의 예상 작업 시간을 다룬다. 이동·임의 대기, 제작 실패나 추가 성공, 현재 진행 중인 작업은 자동 반영하지 않는다. 예상 슬롯 수는 사용자가 정하며 게임에서 실제 작업을 예약하지 않는다.

### 조달 관리와 시세 API

[조달 관리](windows-rust/src/merchant.rs) · [한도 집계](windows-rust/src/merchant/limits.rs) · [표 입력](windows-rust/src/merchant/table.rs) · [거래소 CLI](windows-rust/src/cli/market.rs) · [응답 검증](windows-rust/src/cli/market/quotes.rs)

| API | 본문과 결과 |
|---|---|
| `POST /api/merchant/read` | `{"character_id":1,"needs":[{"name":"가상 원목","qty":9}]}`. 요청한 필요량으로 `offers`별 횟수와 가능 여부를 계산한다. 필요량을 생략한 품목은 1개 기준이다. |
| `POST /api/merchant/save` | `offer`에 아래 예시의 거래 조건을 넣는다. 수정할 때는 해당 항목의 `id`를 포함한다. |
| `POST /api/merchant/remove` | `id`로 항목을 비활성화한다. 같은 조건으로 다시 등록하면 기존 횟수를 반영한다. |
| `POST /api/merchant/import` | `kind`에 `trade` 또는 `shop`, `text`에 TSV·CSV, `apply`에 미리보기 `false` 또는 저장 `true`를 지정한다. |
| `POST /api/merchant/record` | `character_id`, 항목 `id`와 완료 횟수 `count`를 보낸다. 최근 기록 취소 시 `count` 대신 `undo_id`에 `last_record.id`를 넣는다. |
| `POST /api/merchant/settings` | `reset_day`는 월요일 1~일요일 7, `reset_hour`는 한국 시간 0~23이다. |
| `GET /api/market` | 저장한 전체 `entries`를 반환한다. 각 항목은 `name`, `matched`, `checked_at`과 규격별 `rows`를 포함한다. |
| `POST /api/market/prices` | `{"names":["가상 원목"],"exact":true}`로 정확한 이름을 최대 20개까지 조회한다. 부분 검색은 `exact:false`와 이름 하나를 사용한다. |
| `POST /api/market/detail` | `{"id":"조회한 행 ID"}`로 캐시에서 규격을 가져와 해당 품목의 상세 시세를 갱신한다. 두 시세 POST는 조회한 항목만 반환한다. |

~~~json
{
  "character_id": 1,
  "offer": {
    "kind":"trade", "name":"가상 원목", "qty":3,
    "npc":"예시 상인", "region":"예시 마을", "variant":"연습",
    "inputs":[{"name":"가상 밀","qty":2},{"name":"가상 양털","qty":1}],
    "period":"daily", "limit":5, "scope":"character"
  }
}
~~~

- `trade`는 1회 요구 재료 전체를 `inputs`에 넣는다. `shop`은 `inputs`를 비우고 1회 가격 `price`를 골드로 넣는다. `daily`와 `weekly`는 `limit`을 양의 정수로, `unlimited`는 `null`로 보낸다. 등록 표는 [일괄 등록 예시](windows-rust/README.md#교환과-상점-표-붙여넣기)를 따른다.
- 일일은 매일 오전 6시, 주간은 월요일 오전 6시(한국 시간)가 기본값이다. [넥슨 초기화 안내](https://mabinogimobile.nexon.com/Support/FAQ/2752952) 초기화 시각마다 기존 기록을 지우지 않는다. 조회할 때 가장 최근 경계부터 취소되지 않은 거래만 집계한다. `scope`가 `character`이면 해당 캐릭터만, `server`이면 같은 계정 별칭과 서버의 캐릭터를 합산한다. 기록 추가 시 남은 한도 확인과 쓰기를 같은 트랜잭션에서 처리한다.
- 품목별로 필요 수량을 1회 획득량으로 나눠 올림한 `batches`를 구하고 `materials`의 요구 재료와 `cost`의 총 골드, `remaining`과 `possible`을 제공한다. 재고·골드가 불충분하게 조회돼 판단할 수 없으면 `possible`은 `null`이다. 품목 간 재고나 지출을 예약하지 않는다. 기록 버튼은 재고나 잔액을 바꾸지 않는다.
- 거래소 조회는 앱이 정해 둔 명령과 JSON 인수 하나만 사용한다. 일반 검색과 큰따옴표로 감싼 정확한 이름 검색을 구분한다. 품목명은 2~160자로 제한한다. 시세판은 5초 이내에 같은 값을 반환할 수 있다. 상세 요청을 1초 간격으로 보낸다. 명령, 조회명, 행의 규격이나 가격대가 맞지 않거나 부분 응답이면 이전 캐시를 유지한다.
- `Matched:false`는 거래 가능 품목 없음, `InStock:false`는 품절이다. `checked_at`은 목록 조회 시각, `detail_at`은 해당 규격의 상세 조회 시각이다. 일반 시세 갱신 시 이전 상세 수량을 버린다. 사용자가 접속 중인 게임의 시세이며 프로필 전환만으로 갱신되지 않는다.
- 데카 단가 × 부족량은 수량을 확인하기 전의 예상액이다. 상세 가격이 있으면 각 가격대의 실제 수량 범위에서만 소계를 합산한다. 최저 세 가격대까지의 수량이 부족하면 남은 수량과 금액 미정을 표시한다. 데카와 골드를 환산하지 않으며 게임 거래는 실행하지 않는다.

### 확률·통계와 조달 상태

[통계 서비스](windows-rust/src/stats.rs) · [스냅샷 비교](windows-rust/src/stats/delta.rs) · [표 검증](windows-rust/src/stats/table.rs) · [집계](windows-rust/src/stats/summary.rs)

모든 통계 요청은 로컬 JSON POST다. `scope` 기본값은 `character`이다. 캐릭터 미선택 시에는 공통 공식 확률만 조회한다. `all`은 DB 전체 캐릭터를 합산한다. 합산 화면에서도 실측 저장 대상과 전후 비교 대상은 반드시 `character_id`로 지정한다.

| 경로 | 입력과 결과 |
|---|---|
| `/api/stats/read` | `character_id`, `scope`에 따라 `summary`, 최근 미취소 `observations` 최대 100건과 `activities`를 반환한다. 최근 목록에 캐릭터명·서버·계정 별칭을 포함한다. |
| `/api/stats/rate` | `activity`, 선택 `condition`, `item`, 숫자 `percent`, 선택 `source`와 `effective_date`로 새 이력을 추가한다. |
| `/api/stats/rate-history` | 활동·조건·아이템 조합의 `history`를 최근 저장 순서로 반환한다. |
| `/api/stats/import` | `text`에 UTF-8 CSV 또는 TSV를 보낸다. `apply:false`면 변경될 `rates`만 반환한다. 각 행의 `change`는 `add` 또는 `update`다. `apply:true`면 다시 비교한 후 변경된 행만 저장한다. |
| `/api/stats/delta` | 같은 캐릭터의 `before_run`, `after_run`을 지정한다. `item`이 있으면 `before`, `after`, `change`를, 생략하면 `changed` 및 동명 다중 품목명 `ambiguous`를 반환한다. 두 방식 모두 `locations`를 포함한다. |
| `/api/stats/observe` | 활동·조건·아이템, `attempts`, `quantity`, 선택 `successes`와 `note`를 받는다. 전후 비교 시 두 실행 ID와 `confirmed:true`가 필요하다. |
| `/api/stats/cancel` | `observation_id`의 취소 이력을 추가한다. 캐릭터별 범위에서 다른 캐릭터의 기록은 취소할 수 없다. |

쓰기는 SQLite `IMMEDIATE` 트랜잭션에서 검사와 저장을 처리하고 같은 범위의 새 조회 결과를 반환한다. 표는 BOM을 제거하고 `exchange::check_quotes`와 CSV 파서로 검증한다. **활동, 아이템, 공식 확률(%)** 열은 필수다. 조건·출처·적용일은 선택이며 확률 값 끝에 %를 붙여도 된다. 같은 조합의 중복 행 또는 잘못된 행이 있으면 전체 등록을 거부한다.

활동과 아이템은 각 1~160자, 조건은 200자, 출처는 1,000자, 메모는 300자까지 허용한다. 공식 확률은 0~100의 유한수이고 적용일은 유효한 `YYYY-MM-DD`여야 한다. 적용일은 이력으로 보존하고 최신 공식 확률은 마지막으로 저장한 행을 쓴다. 공식 확률만 있는 조합은 시도 수와 기록 수가 0이고 실측 지표는 `null`이다.

- 전후 비교는 같은 캐릭터의 정상 실행 두 건 중 이전 조회 시각이 더 빠르고 정상 저장 위치 집합이 비어 있지 않으며 정확히 일치할 때 허용한다. 해당 두 실행의 직접 관측값만 더한다. 이름이 같은 품목 ID가 여러 개면 해당 품목의 단일 비교를 거부한다. 서버는 저장 시 차이를 다시 계산해 원본 순변동 `raw_change`와 확인한 획득 수를 각각 보존한다.
- 시도 수는 1~10억, 획득 수는 0~1조 범위의 정수다. 성공 횟수는 0 이상이며 시도 수와 획득 수 중 작은 값을 넘을 수 없다. 획득 수가 양수이면 성공 횟수는 양수이거나 미입력이어야 한다. 캐릭터·활동·조건·전후 구간이 같은 미취소 기록은 품목 중복을 거부하고 다른 품목에는 동일한 시도 수를 요구한다.
- 활동·조건·품목별 미취소 기록 건수 `sample_count`, 총 시도 수 `attempts`, 총 획득 수 `quantity`를 합산한다. `yield_per_attempt = quantity / attempts`는 개/회 단위다. 성공 횟수가 한 건이라도 비면 `successes`, `success_percent`, `ci_low_percent`, `ci_high_percent`, `within_ci`를 모두 `null`로 둔다.
- 모든 기록에 성공 횟수가 있으면 `n = attempts`, `p = successes / n`, `z = 1.959963984540054`로 둔다. 실측 성공률은 `100p`이고 95% Wilson 구간은 `100 × (p + z²/(2n) ± z√((p(1−p) + z²/(4n))/n)) / (1 + z²/n)`이다. 양 끝을 0~100으로 제한한다. 공식 확률이 있을 때만 반올림 전 양 끝값을 포함해 `within_ci`를 판단한다. 개/회에는 이 구간을 적용하지 않는다.

### 재고·골드 추이

[`GET /api/trends`](windows-rust/src/inventory/trends.rs)는 `character_id` 필수, `days`는 1~3650일 또는 생략 시 전체다. `item`은 동명 품목 합산, `item_id`는 단일 품목이며 동시에 지정할 수 없다. 둘 다 생략하면 `item:null`이다. `items`에는 기간과 무관하게 해당 위치 이력에 나타난 품목명만 담는다.

- 정상 위치 스냅샷을 `(captured_at, run_id)` 순으로 재생한다. 해당 시점의 조회 시각과 실행 ID를 모두 넘지 않는 마지막 정상 수량을 위치별로 이월한다. 기간 시작 전 상태도 반영한 뒤 범위 밖 포인트만 제외한다. 실패한 위치는 이월하고 성공한 빈 위치는 0이다. 같은 계정·서버의 공용 위치를 한 번만 반영한다.
- `item.points`는 실행 번호, 시각, 가방·개인·공용, 확인분 `subtotal`을 담는다. 세 위치가 확인되기 전에는 `total:null`이다. `multiple_variants`는 여러 ID를 합산했을 때 참이다. `gold.points`는 선택한 캐릭터가 실제로 저장한 실행 번호·시각·잔액 `amount`만 담는다.
- 요약의 `count`, `min`, `max`, `latest`는 기간 내 확인분 소계 또는 잔액을 사용한다. 두 점 이상일 때만 `net_change`를 마지막 값에서 첫 값을 빼서 계산한다. [내장 SVG 그래프](windows-rust/web/static/chart.js)는 조회 순서대로 점을 배치하고 키보드 이동, 포인터 읽기와 펼칠 수 있는 수치 표를 제공한다.

[조달 상태 필터](windows-rust/web/static/supply.js)는 교환·상점의 1회 기준 `possible === true`, `remaining > 0`, `remaining === 0`, `affordable === false`를 각각 사용한다. 무제한과 미확인 값은 남은 횟수 통계에서 제외한다. 재료·골드 부족과 횟수 소진은 동시에 성립할 수 있다. 검색과 주기, 상태 필터는 함께 적용한다. 상단 요약은 선택한 탭 전체의 직접 기록을 기준으로 하며 거래소에서는 숨긴다.

### Windows 업데이트 API

[버전 확인](windows-rust/src/update.rs) · [릴리스와 해시 검증](windows-rust/src/update/release.rs) · [파일 교체 및 복구](windows-rust/src/update/files.rs)

| API | 처리 방식 |
|---|---|
| `GET /api/update` | 앱 시작 시 확인한 `current`, `supported`, `available`과 Windows에서의 확인 성공 여부 `checked`를 반환한다. 새 버전이 있으면 `version`을 제공한다. |
| `POST /api/update/check` | `{}`로 공개 GitHub Releases를 다시 확인한다. 오프라인일 때도 로컬 앱을 계속 실행한다. |
| `POST /api/update/install` | 예시 `{"version":"v0.5.1"}`. 실제 확인된 후보와 현재 공개 후보가 모두 일치할 때만 교체한다. 성공하면 `{"status":"restarting"}`을 반환한다. |

1. Windows에서만 `yun2099/erin-notebook`의 공개 릴리스를 HTTPS로 확인한다. 현재보다 높은 정식 `vX.Y.Z` 태그만 허용한다. 브라우저는 설치할 경로나 URL을 지정할 수 없다. 설치 버튼을 누르기 전에는 실행 파일을 내려받지 않는다.
2. 릴리스의 `erin-notebook.exe.sha256`과 `erin-notebook.exe`를 받는다. 크기와 SHA-256을 검증하고 제공된 GitHub 자산 해시와도 대조한다. 실행 파일 옆의 임시 파일에 저장한 뒤 다시 해시를 확인한다. 체크섬은 동일 릴리스의 파일 일치 여부를 확인하는 용도다.
3. 기존 파일을 덮어쓰지 않고 `.old`로 옮긴 뒤 새 파일을 배치한다. `--portable`과 `--no-browser`를 유지한 채 새 프로세스를 시작한다. 새 프로세스는 기존 서버 잠금이 풀릴 때까지 기다린다. 교체나 즉시 시작에 실패하면 원래 파일로 복원을 시도하고 수동 다운로드 링크를 표시한다.
4. 새 앱이 실행된 뒤 `.old.sha256`의 기록과 원본·새 실행 파일의 해시가 일치해야 이전 파일을 정리한다. 업데이트 모듈은 DB를 열지 않는다. 앱은 기존 저장 위치에 필요한 테이블만 초기화한다.

## 3. SQLite ERD

[기본 재고 테이블](windows-rust/migrations/001_inventory.sql) 7개에 골드 이력, 제작·가공 목록, 레시피 편집값, [교환·상점 테이블](windows-rust/src/merchant/schema.sql) 4개와 [거래소 시세](windows-rust/src/cli/market/cache.rs)를 더한 기존 15개 테이블에 [확률·통계 테이블](windows-rust/src/stats/schema.sql) 5개를 추가해 총 20개를 사용한다. v0.4.0의 기존 테이블과 행은 유지한다. 시작 시 기존 초기화에 이어 통계 테이블과 인덱스가 없을 때만 생성한다.

~~~mermaid
erDiagram
    profiles ||--o{ characters : contains
    profiles ||--o{ locations : owns
    characters |o--o{ locations : personal
    characters ||--o{ sync_runs : requests
    sync_runs ||--o{ snapshots : captures
    sync_runs ||--o| gold_snapshots : records
    master_items {
        text topic PK
        text display_name PK
        text variant PK
        text updated_at
        text item_json
    }
    recipe_edits {
        text topic PK
        text display_name PK
        text variant PK
        text patch_json
    }
    merchant_offers ||--o{ merchant_usage : records
    characters ||--o{ merchant_usage : completes
    merchant_usage ||--o| merchant_cancellations : cancels
    merchant_reset {
        int singleton PK
        int reset_day
        int reset_hour
    }
    market_cache {
        text display_name PK
        text checked_at
        text rows_json
    }
    locations ||--o{ snapshots : history
    snapshots ||--o{ stock_lines : includes
    items ||--o{ stock_lines : identifies
~~~

| 테이블 | 키와 역할 |
|---|---|
| profiles | 계정 별칭과 서버 조합이 유일 |
| characters | 프로필과 캐릭터 키 조합이 유일 |
| locations | 가방·개인은 캐릭터당 각 하나. 공용은 캐릭터 참조 없이 프로필당 하나로 부분 고유 인덱스 적용 |
| items | 공식 품목 ID와 구분값을 우선 사용하고 없으면 로컬 키로 관리 |
| sync_runs | 요청 ID, 내용 검증값, 캐릭터, 조회·수신 시각, 상태 |
| snapshots | 실행 ID와 위치 ID가 유일. 출처·완료 상태·실패 사유 기록 |
| stock_lines | 스냅샷과 품목 ID가 복합 기본키. 동일 품목의 여러 스택을 합산 |
| gold_snapshots | 실행 ID를 기본키로 사용. 잔액 0과 조회 기록 없음을 구분 |
| master_items | 분류·표시 이름·변형의 복합 기본키. 항목별 최종 수집 시각과 선별한 필드를 JSON으로 저장 |
| recipe_edits | 같은 복합 기본키로 공식 항목의 변경값 또는 직접 등록한 항목을 저장. 직접 등록도 가능하도록 공식 원본에 대한 외래 키는 두지 않음 |
| merchant_offers | 종류·품목명·NPC·지역·구분이 유일. 획득량, 전체 요구 재료 또는 골드, 제한 주기와 범위, 활성 여부 |
| merchant_usage | 캐릭터와 거래 항목 참조, 완료 횟수와 당시 조건, 기록 시각 |
| merchant_cancellations | 취소 대상 거래 기록 ID가 기본키. 원본 보존 |
| merchant_reset | DB 단위로 한 행. 한국 시간 기준 초기화 요일과 시각 |
| market_cache | 표시 이름이 기본키. 목록 시각과 규격·가격·매물 수량을 저장하며 응답의 즐겨찾기 값은 제외 |

마스터 목록과 레시피 편집값은 같은 DB의 모든 프로필이 공유한다. 공식 목록을 다시 수집해도 변경한 값은 유지되고 수정하지 않은 필드는 최신 공식값을 따른다. 마스터 화면의 시각은 해당 분류의 최근 갱신 시각이다. 보유량·성공률·가능 여부는 항목마다 수집 당시 캐릭터와 시점이 다를 수 있다.

공용보관함은 같은 계정 별칭과 서버의 캐릭터가 공유한다. 재고와 계산기에서는 선택한 캐릭터의 가방과 개인보관함에 공용 위치를 한 번만 더한다. [넥슨 보관함 안내](https://mabinogimobile.nexon.com/Info/Guide/2751077)

목표 레시피·수량, 시설 레벨과 슬롯 설정, 하위 레시피 선택은 브라우저의 `localStorage`에 캐릭터 ID별로 기억한다. 캐릭터 미선택 시에는 별도 키를 쓴다. 브라우저나 포트가 달라지면 이전 계산 설정을 읽을 수 없지만 같은 DB의 재고와 레시피는 유지된다.

### 확률·통계 ERD

~~~mermaid
erDiagram
    activities ||--o{ official_rates : published
    items ||--o{ official_rates : target
    activities ||--o{ observations : samples
    characters ||--o{ observations : performs
    sync_runs |o--o{ observations : before
    sync_runs |o--o{ observations : after
    observations ||--|{ observation_items : yields
    items ||--o{ observation_items : obtained
    observations ||--o| observation_cancellations : cancels
~~~

| 테이블 | 키와 역할 |
|---|---|
| activities | 활동명과 조건 조합이 유일하다. 조건 생략 시 빈 문자열을 사용한다. |
| official_rates | 활동·품목 FK, 확률·출처·적용일·기록 시각을 추가 전용 이력으로 저장한다. |
| observations | 캐릭터·활동 FK, 시도 수, 전후 실행 FK 쌍, 메모와 기록 시각을 저장한다. 두 실행은 모두 없거나 서로 다른 두 값이어야 한다. |
| observation_items | 기록 ID와 품목 ID가 복합 PK다. 획득 수·성공 횟수·원본 순변동을 구분한다. |
| observation_cancellations | 실측 ID가 PK이자 FK다. 취소 시각만 추가하고 원본을 보존한다. |

공식 확률과 실측 품목은 `items`에서 `external_key IS NULL AND name=? AND variant=''`인 로컬 항목을 공유한다. 확률만 등록해도 재고 스냅샷은 바뀌지 않는다.

기존 Python 앱의 재고는 CSV로 내보내고 Windows 앱의 미리보기에서 내용을 확인한다. 이전 이력까지 필요한 경우 원본 DB를 따로 보존한다. Rust 앱끼리 업데이트할 때는 같은 저장 모드의 기존 SQLite DB를 사용한다.

## 4. Rust 프로젝트와 Windows 배포

~~~text
Cargo.toml · Cargo.lock · rust-toolchain.toml
.cargo/config.toml                   MSVC 타깃에만 정적 CRT 설정
.github/workflows/build-windows.yml  Windows 검증 후 아티팩트 업로드
.github/scripts/smoke-windows.ps1    단독 실행과 동기화 검증
.github/scripts/fixture-cli.rs       CI 전용 모의 CLI. 배포물에서 제외
windows-rust/
  Cargo.toml
  src/
    main.rs · server.rs     시작, 포트, 브라우저, 실행 잠금, 종료
    lib.rs · http.rs         앱 서비스와 Axum 라우팅
    cli.rs · cli/             공식 CLI 자동 연결, 명령 캐시, 묶음 생성과 재고 검증
    connector.rs             구버전 MCP 호환 API
    inventory.rs · inventory/  검증, 트랜잭션 및 시점별 재고 조회
    inventory/trends.rs     위치별 이월과 캐릭터별 골드 추이
    stats.rs · stats/        공식 확률 이력, 실측 기록과 집계, 전후 비교
    master.rs · master/      제작·가공 검증과 저장
    recipes.rs · recipes/    공식 목록과 편집값 병합, 표 미리보기와 저장
    planner.rs · planner/    다단계 재고 차감, 시설별 시간 계산 및 테스트
    merchant.rs · merchant/  교환·상점, 잔여 한도 및 조달 비용
    cli/market.rs · cli/market/  거래소 조회, 가격대 검증과 캐시
    update.rs · update/      Windows 정식 버전 확인, 무결성 검사 및 교체
    exchange.rs              CSV·TSV 입출력
  migrations/                실행 파일에 포함할 SQL
  web/                       HTML·CSS·JS·SVG
  web/static/stats*.js       확률 · 통계 메뉴 및 입력 화면
  web/static/chart.js        통계 탭과 재고 상세의 공용 SVG 그래프
  tests/                     HTTP 통합 테스트
  send-sync.ps1              선택 사항인 JSON 전송 도구
~~~

`rust-embed`로 웹 자산을 묶고 `rusqlite`의 `bundled`로 SQLite를 포함한다. DB 작업은 Tokio의 비동기 요청 처리를 막지 않도록 분리한다. [rust-embed](https://docs.rs/rust-embed/latest/rust_embed/) · [rusqlite](https://github.com/rusqlite/rusqlite) · [Tokio](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html)

1. DB는 기본적으로 `%LOCALAPPDATA%\ErinNotebook\erin.sqlite3`에 둔다. `--portable`에서는 실행 파일 옆 `data\erin.sqlite3`를 사용한다. 쓰기 권한이 없으면 경로를 안내하고 조용히 다른 DB로 전환하지 않는다.
2. 준비된 서버의 주소를 기본 브라우저에서 연다. 8000번이 사용 중이면 새 포트와 POST 주소를 화면에 표시한다. 같은 데이터 폴더로 재실행하면 현재 화면을 다시 연다. 종료 버튼을 누르면 진행 중인 요청을 마무리하고 주소 파일과 잠금을 정리한다.
3. CSV 내보내기에는 UTF-8 BOM과 CRLF를 적용한다. 가져오기에서는 BOM 유무를 모두 처리하고 수량과 열 제목을 검증한다. [Microsoft Excel 안내](https://support.microsoft.com/en-us/excel/opening-csv-utf-8-files-correctly-in-excel)

### 빌드

Windows용 최종 빌드와 실행 검증에는 GitHub Actions의 Windows x64 환경을 사용한다. 직접 빌드하는 장비에는 Rust MSVC, Visual Studio C++ Build Tools 및 Windows SDK를 준비한다. [Rust Windows MSVC 지원](https://doc.rust-lang.org/rustc/platform-support/windows-msvc.html) · [빌드 전제 조건](https://rust-lang.github.io/rustup/installation/windows-msvc.html)

Mac에서는 프로젝트 루트에서 `cargo test --locked`로 검증한다. MSVC 런타임의 정적 링크 설정을 타깃에만 적용한다. [Rust 링크 설정](https://doc.rust-lang.org/reference/linkage.html)

~~~toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
~~~

Windows 개발자 PowerShell에서 프로젝트 루트를 기준으로 실행한다.

~~~powershell
rustup target add x86_64-pc-windows-msvc
cargo test --release --locked --workspace --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc --bin erin-notebook
dumpbin /DEPENDENTS .\target\x86_64-pc-windows-msvc\release\erin-notebook.exe
~~~

실행에는 `target\x86_64-pc-windows-msvc\release\erin-notebook.exe` 한 파일만 필요하다. Windows 빌드는 실행 검사를 통과한 파일의 SHA-256을 `erin-notebook.exe.sha256`에 적어 두 파일을 모두 아티팩트로 올린다. 릴리스 작업은 아티팩트를 다시 검증해 동일한 두 파일을 배포한다. [DLL 의존성 검사](https://learn.microsoft.com/en-us/cpp/build/reference/dependents?view=msvc-170)와 함께 Python·Node·개발 도구가 없는 Windows 10/11 x64에서 실행과 재시작, 한글 경로, 브라우저 열기, CSV 왕복을 검증한다. DB와 내보낸 파일은 실행 중 따로 생성된다.

## 5. 검증 범위

[Windows 실행 검사](.github/scripts/smoke-windows.ps1)는 게임이 설치되지 않은 환경에서 [모의 CLI](.github/scripts/fixture-cli.rs)를 사용한다. 일반 조회 명세와 Windows 명세를 구분해 검증한다. Windows 모의 명세에는 인수 없는 조회 7개, 품목 지정이 필요한 거래소 조회 2개, 제외 대상 3개, 상태·명세 명령 2개를 넣었다. 실제 게임 대조는 [Windows 확인 절차](WINDOWS_CLI_CHECK.txt)를 따른다.

| 검증 대상 | 입력 | 기대 결과 |
|---|---|---|
| DB 호환 | v0.4.0의 재고·골드·마스터·레시피·조달·시세가 있는 DB를 다시 열고 실측 저장 | 기존 조회 결과 보존, 재시작 후 통계 유지, 외래 키 오류 없음 |
| 확률 표 | UTF-8 BOM, 인용된 쉼표, 잘못된 한 행, 동일 표 재적용 | 미리보기 무변경, 오류 시 전체 취소, 변경된 이력만 추가 |
| 실측 | 10회 시도 중 0·5·10회 성공, 성공 횟수 미입력 기록 추가 | Wilson 경계와 중간값 검증, 누락 시 성공 지표만 숨김 |
| 전후 비교 | 위치 불일치, 역순, 중복, 미확인, 취소 후 재등록 | 앞의 네 경우 거부, 취소 후 재등록 허용 |
| 추이 | 기간 밖 최초 동기화, 다른 캐릭터의 공용 변경, 소급 입력 | 이전 재고 이월, 공용 반영, 골드 분리, 시점 조회 결과와 일치 |
| CLI 묶음 | 모의 명세에 인수 없는 조회 2개, 변경 명령, 필수 인수가 있는 명령을 포함 | 허용된 조회만 실행. 한글 원본 응답과 제외 사유 보존. 최신 동기화 번호 및 재고 CSV 유지 |
| Windows 명세 | 검토한 31개 명령의 구조와 대조 | 묶음 조회 후보 8개, 묶음에서 제외 23개. 채집 대상은 묶음에서만, 거래소 2개는 품목 지정 시에만 조회 |
| 거래소 | 모의 원목 12데카 2개, 15데카 4개. 부족분 8개 | 확인한 6개 소계 84데카, 남은 2개 비용 미정. 상세 시세와 시각 유지 |
| 교환 제한 | 일일 최대 5회, 2회 사용 | 3회 남음. 취소 또는 다음 초기화 후 5회 |
| 업데이트 | 정식 릴리스와 체크섬, 교체 실패, 재시작 | 해시 불일치 거부. 원래 파일 복구와 앱이 만든 백업 정리 검사 |
| 부가 조회 | 캐릭터 정보, 가방 무게, 진행 중·완료 작업을 모의 응답으로 제공 | 서버명만 반환하고 소수점 무게를 우선 표시. 가공 완료 건수와 남은 시간 대조. 수령 명령 제외 |
| 표 등록과 시간 | 1회 2개 산출, 기본 120초, 2레벨 단축 10초, 목표 5개 | 미리보기 후 DB 미변경. 등록 후 3회 작업, 순차 330초, 슬롯 2개 220초 |
| 재고 차감 | 목표 39개, 1회 2개 산출·원목 3개 사용, 세 위치 원목 56개 | 원목 60개 중 56개를 차감하고 4개 부족 |
| 골드 보존 | 잔액 100 확인 후 재고만 성공하고 재화 조회 실패 | 새 재고와 이전 잔액 100 및 원래 조회 시각 표시 |
| 마스터 병합 | 제작 미해금, 가공은 기존 항목의 부족 목록 생략 | 제작 보존. 갱신한 가공 항목의 과거 부족분 삭제 |
| 선택 검증 | 허용된 명령 ID와 임의 문자열을 함께 제출 | HTTP 422 응답. 선택한 명령 전체를 실행하지 않음 |
| 공용보관함 | 같은 계정·서버에서 A 가방 2개, B 가방 4개, 공용 10개, 개인은 모두 0개 | A로 조회하면 12개, B로 조회하면 14개 |
| 불완전하거나 늦은 응답 | 가방 5개 조회 성공 후 2개만 담긴 불완전 응답 수신. 이후 더 오래된 1개짜리 정상 기록 수신 | 최근 정상값 5개 유지. 이전 시점의 기록은 이력으로 보관 |
| 공통 하위 재료 | 두 상위 작업이 같은 중간재를 3개씩 사용. 중간재 재고 1개, 1회 산출 2개 | 필요량 6개에서 재고를 한 번 차감. 3회 가공하고 1개 남음 |
| 시설 병렬 처리 | 독립된 제련 30초 2회와 목공 50초 1회가 끝나면 조립 20초 1회 시작 | 순차 130초, 시설별 80초, 가상 동시 슬롯 3개에서 70초 |

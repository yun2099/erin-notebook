# 에린 수첩 v0.2.2 · Windows Rust 설계와 구현 범위

승인된 설계 · 대상 Windows 10/11 x64 · 배포물 `erin-notebook.exe`

[실행 및 빌드 안내](windows-rust/README.md) · [Windows CI](.github/workflows/build-windows.yml)

기존 Python 앱과 DB는 보존한다. Rust 앱은 별도 SQLite DB에 재고 이력, 골드 잔액, 제작·가공 목록을 저장한다. 다단계 계산, 교환·상점 자료 등록, 드랍 통계는 후속 설계다.

## 1. Windows 명세와 확인 범위

확인한 `capabilities`에는 31개 명령의 이름·설명·출력 예시가 있었다. 제공된 묶음의 `results`는 비어 있어 실제 응답은 아직 확인하지 못했다. 아래 표는 **명세에서 확인한 출력과 앱의 처리 기준**이다. 이 명세에서 8개를 조회 후보로 허용하고 23개를 제외한다. 실제 목록은 연결된 CLI의 버전에 따라 달라질 수 있다.

| 조회 명령 | 출력 예시의 구조 | v0.2.2 처리 |
|---|---|---|
| `get_items` | 품목 배열. `DisplayName`, `Count`, `Location`, `Category`, `CategoryDisplayName`, `IsLocked` | 위치·이름별 수량을 합산해 재고 저장. 잠긴 품목 포함 |
| `get_currencies` | 재화 배열. `DisplayName`, `Amount` | 캐릭터별 골드만 저장 |
| `get_inventory` | 현재·최대 가방 무게 객체 | 묶음에서 확인 |
| `get_my_info` | `RealmName`, `Level`, `LivingSkills` 등 캐릭터 정보 객체 | 묶음에서 확인. 프로필 자동 지정에는 사용하지 않음 |
| `get_gatherable_items` | `items` 배열에 `DisplayName`, `ToolOk` | 묶음에서 현재 채집 대상과 도구 상태 확인 |
| `get_craftable_items` | `craftingUnlocked`, `items` 배열과 항목별 `Ingredients` | 제작 목록, 1회 산출량·전체 투입 재료, 성공률 저장 |
| `get_alterable_items` | `items` 배열과 항목별 `MissingIngredients` | 가공 목록, 1회 산출량과 수집 당시 부족 재료 저장 |
| `get_altering_works` | `completedCount`, `works` 배열에 시설·상태·`RemainingSeconds` 등 | 묶음에서 진행 상황 확인 |

명세에 나온 거래소 시세는 데카 단위이며 조회 조건이 필요하다. 현재 명세로는 물물교환 조건, 골드 상점 가격·일일 및 주간 한도, 가공의 전체 투입량·기본 시간, 공식 드랍 확률과 시도별 결과를 확인할 수 없다. 작업의 남은 시간을 1회 가공 시간으로 사용하지 않는다.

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
- **마스터 데이터 1회 수집**은 저장된 목록을 열고 창 안의 수집 버튼으로 제작·가공을 조회한다. 명세에 따라 두 명령 모두 필터 본문을 생략해 현재 보이는 전체 목록을 요청한다. 각 분류에서 응답에 나온 항목만 교체한다. 미해금, 빈 목록, 형식 오류, 조회 실패 시 해당 분류는 보존한다. 정상인 다른 분류는 갱신할 수 있다.
- 제작은 `DisplayName`과 선택적인 `Variant`, `Craftable`, `ProducedPerCraft`, `Ingredients`를 저장한다. 재료에는 이름과 `Required`, `Owned`가 있다. `SuccessRate`와 `CriticalSuccessRate`는 제공된 경우에만 0~100 범위로 기록한다. 가공은 `DisplayName`, `Alterable`, `ProducedPerWork`와 제공된 `MissingIngredients`를 기록한다. 부족 목록이 생략된 항목에 이전 부족분을 남기지 않는다. 두 분류 모두 명세에 있는 `Reason` 코드만 남기고 알 수 없는 필드는 버린다.

~~~mermaid
flowchart LR
    G[공식 CLI] -->|status + capabilities| C[연결 상태와 명령 캐시]
    C --> B[재고 동기화]
    C --> D[CLI 묶음 받기]
    C --> M[제작·가공 수집]
    M -->|분류별 검증과 병합| T[SQLite 마스터 목록]
    D -->|선택한 명령의 권한과 명세 재확인| E[원본 명세와 조회 응답 JSON 다운로드]
    B -->|저장 대상 지정| R[재고와 골드 조회]
    R --> V[위치와 수량 검증]
    F[파일 가져오기 또는 POST /api/sync] --> V
    V --> S[SQLite 스냅샷]
    S --> U[재고 화면과 CSV]
~~~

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
    "bag": {"complete": true, "items": [{"name": "철광석", "qty": 10}]},
    "personal": {"complete": false, "error": "조회 미완료"}
  }
}
~~~

이 예시는 가방 전체 목록만 교체하고 개인보관함의 실패를 기록한다. 공용보관함은 생략했으므로 유지한다. `complete: true`와 `items: []`를 함께 보냈을 때만 명시적으로 빈 목록으로 처리한다. 위치가 없는 합계는 분배하지 않는다. 재고 페이지를 모두 가져오지 못했다면 해당 위치를 완료로 보내지 않는다.

| API | 용도 |
|---|---|
| `GET /api/cli/status` · `POST /api/cli/check` | 캐시 상태 확인 및 즉시 재확인 |
| `GET /api/cli/capabilities` | 현재 연결된 공식 CLI의 원본 명세. **명세 파일 받기**에서 `cli-capabilities.json`으로 저장 |
| `GET /api/cli/overview` | 명세 버전 `revision`, 주제별 `groups`와 명령 ID·이름, 제외 수 `skipped_count` |
| `POST /api/cli/bundle` | 본문에 `revision`과 `ids` 배열을 전송해 `cli-bundle.json` 다운로드. DB 변경 없음 |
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

## 3. SQLite ERD

[기본 재고 테이블](windows-rust/migrations/001_inventory.sql) 7개에 골드 이력과 제작·가공 목록을 추가한다.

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
| master_items | 분류·표시 이름·종류의 복합 기본키. 항목별 최종 수집 시각과 선별한 필드를 JSON으로 저장 |

마스터 목록은 같은 DB의 모든 프로필이 공유한다. 화면 시각은 해당 분류의 최근 갱신 시각이다. 보유량·성공률·가능 여부는 항목마다 수집 당시 캐릭터와 시점이 다를 수 있다.

공용보관함은 같은 계정과 서버의 캐릭터가 공유한다. 1차는 선택한 캐릭터의 가방과 개인보관함에 공용 위치를 한 번만 더한다. 이후 전체 캐릭터 합산 시에도 위치 ID를 먼저 중복 제거한다. [넥슨 보관함 안내](https://mabinogimobile.nexon.com/Info/Guide/2751077)

### 후속 단계의 ERD

~~~mermaid
erDiagram
    profiles ||--o{ facilities : configures
    items ||--o| recipes : output
    recipes ||--|{ recipe_lines : inputs
    items ||--o{ recipe_lines : ingredient
    recipes ||--o{ recipe_times : duration
    items ||--o{ offers : acquired
    offers ||--o{ offer_lines : payment
    items ||--o{ offer_lines : required
    offers ||--o{ offer_usage : usage
    characters ||--o{ offer_usage : records
    activities ||--o{ official_rates : published
    items ||--o{ official_rates : target
    activities ||--o{ observations : samples
    characters ||--o{ observations : performs
    sync_runs |o--o{ observations : before
    sync_runs |o--o{ observations : after
    observations ||--|{ observation_items : yields
    items ||--o{ observation_items : obtained
~~~

- **가공** — 기존 구조에 맞춰 품목당 한 레시피, 산출 한 종류와 수량, 여러 재료를 지원한다. 목표 보유량에서 재고를 빼고 공통 재료 수요를 합쳐 올림한다. 잉여분을 재사용하며 순환은 거부한다. 현재 시설 레벨별 시간이 없으면 기본 시간을 쓴다.
- **병렬 계산** — 기본은 한 시설 안에서 순차 처리한다. 서로 다른 시설의 작업은 선행 재료 확보 후 병렬 배치할 수 있다. 별도 가정 모드에서 1~64개의 가상 슬롯을 선택할 수 있게 한다. 누적 작업 시간과 예상 경과 시간을 분리한다. 예약 수와 동시 가공 수를 구분한다. [넥슨 가공 안내](https://mabinogimobile.nexon.com/Info/Guide/2751068)
- **조달** — 부족한 품목마다 직접 가공의 투입량과 시간, 교환 요구량, 구매 묶음과 골드, 한도 적용 후 남는 부족량을 비교한다. 이용 실적이 없으면 최대 한도와 실제 잔여 여부를 구분한다. CSV·JSON 입출력, Excel·구글 시트 TSV 붙여넣기, 미리보기와 수정을 제공한다.
- **통계** — 공식 확률은 출처·조건·적용일을 보존한다. 같은 캐릭터와 위치 범위의 전후 기록을 비교하고 소비·이동을 확인한 뒤 누적한다. 총 획득량을 총 시도 수로 나눈 값은 개/회로 표시한다. 성공한 시도 수가 있을 때만 성공률을 별도로 표시한다.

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
    master.rs · master/      제작·가공 검증과 저장
    exchange.rs              CSV·TSV 입출력
  migrations/                실행 파일에 포함할 SQL
  web/                       HTML·CSS·JS·SVG
  tests/                     HTTP 통합 테스트
  send-sync.ps1              선택 사항인 JSON 전송 도구
~~~

기존 화면은 정적 자산으로 재사용하고 1차에서 지원하는 메뉴만 표시한다. `rust-embed`로 웹 자산을 묶고 `rusqlite`의 `bundled`로 SQLite를 포함한다. DB 작업은 Tokio의 비동기 요청 처리를 막지 않도록 분리한다. [rust-embed](https://docs.rs/rust-embed/latest/rust_embed/) · [rusqlite](https://github.com/rusqlite/rusqlite) · [Tokio](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html)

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

배포 대상은 `target\x86_64-pc-windows-msvc\release\erin-notebook.exe` 한 개다. [DLL 의존성 검사](https://learn.microsoft.com/en-us/cpp/build/reference/dependents?view=msvc-170)와 함께 Python·Node·개발 도구가 없는 Windows 10/11 x64에서 실행과 재시작, 한글 경로, 브라우저 열기, CSV 왕복을 검증한다. DB와 내보낸 파일은 실행 중 따로 생성된다.

## 5. 단계별 완료 조건

1. **재고 MVP** — 공식 도구 확인과 가능한 조회 경로 연결, JSON 수신, 위치별 스냅샷, 다중 캐릭터 조회, 검색, CSV 입출력, 단일 EXE 배포. 실제 MCP 검증과 모의 테스트 결과를 분리해 보고한다.
2. **가공 계산기** — 공통 재료·초과 생산·순환·시설별 시간·병렬 슬롯 검증.
3. **교환·골드 상점** — 표 붙여넣기와 제한 횟수·조달 비용 비교 검증.
4. **확률·실측** — 출처 이력, 재고 차이 보정, 중복 표본 방지와 가중 집계 검증.

### 단계별 검증 예시

아래는 가상 수치로 작성한 단계별 테스트 시나리오다.

| 검증 대상 | 입력 | 기대 결과 |
|---|---|---|
| CLI 묶음 | 모의 명세에 인수 없는 조회 2개, 변경 명령, 필수 인수가 있는 명령을 포함 | 허용된 조회만 실행. 한글 원본 응답과 제외 사유 보존. 최신 동기화 번호 및 재고 CSV 유지 |
| Windows 명세 | 검토한 31개 명령의 구조와 대조 | 조회 후보 8개, 제외 23개. 실제 호출 결과는 Windows에서 별도 확인 |
| 골드 보존 | 잔액 100 확인 후 재고만 성공하고 재화 조회 실패 | 새 재고와 이전 잔액 100 및 원래 조회 시각 표시 |
| 마스터 병합 | 제작 미해금, 가공은 기존 항목의 부족 목록 생략 | 제작 보존. 갱신한 가공 항목의 과거 부족분 삭제 |
| 선택 검증 | 허용된 명령 ID와 임의 문자열을 함께 제출 | HTTP 422 응답. 선택한 명령 전체를 실행하지 않음 |
| 공용 중복과 이동 | 같은 계정·서버에서 A 가방 2개, B 가방 4개, 공용 10개, 개인은 모두 0개. 이후 공용에서 A로 3개 이동 | 캐릭터 전체 합산은 전후 16개, A 가방과 공용의 합은 전후 12개, 획득량은 0개 |
| 불완전하거나 늦은 응답 | 가방 5개 조회 성공 후 2개만 담긴 불완전 응답 수신. 이후 더 오래된 1개짜리 정상 기록 수신 | 최근 정상값 5개 유지. 이전 시점의 기록은 이력으로 보관 |
| 공통 하위 재료 | 두 상위 작업이 같은 중간재를 3개씩 사용. 중간재 재고 1개, 1회 산출 2개 | 필요량 6개에서 재고를 한 번 차감. 3회 가공하고 1개 남음 |
| 시설 병렬 처리 | 독립된 제련 30초 2회와 목공 50초 1회가 끝나면 조립 20초 1회 시작 | 순차 130초, 시설별 80초, 가상 동시 슬롯 3개에서 70초 |
| 실측 표본 누적 | 5회에 0개, 다음 3회에 4개 획득. 획득에 성공한 시도 횟수는 미입력 | 총 8회, 회당 0.5개. 성공 확률은 미표시 |

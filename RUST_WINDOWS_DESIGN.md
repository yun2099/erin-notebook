# 에린 수첩 Windows Rust 설계와 1차 구현

승인된 설계 · 대상 Windows 10/11 x64 · 배포물 `erin-notebook.exe`

[실행 및 빌드 안내](windows-rust/README.md) · [Windows CI](.github/workflows/build-windows.yml)

기존 Python 앱과 DB는 보존한다. 1차 Rust 앱은 별도 DB를 사용한다. 공식 커넥터의 실제 응답과 도구명은 Windows에서 확인 후 매핑한다. 가공, 교환·상점, 통계는 다음 단계의 설계 범위다.

## 1. 공식 CLI 연결과 재고 조회 범위

앱은 공식 CLI의 `status`와 `capabilities`를 직접 호출한다. 실제 게임의 위치별 조회 이름과 결과 형식은 확인 후 반영한다.

넥슨은 PC 접속 중 보유 재료 목록과 진행 중인 가공 상태 등을 확인할 수 있다고 안내한다. 공개 자료에서는 위치별 품목과 수량, 범용 클라이언트용 연결 매개변수까지 확인되지 않았다. [넥슨 AI 커넥터 공지](https://mabinogimobile.nexon.com/News/Notice/3541579) · [사용 가이드](https://mabinogimobile.nexon.com/Info/Guide/3545322)

| 항목 | 공식 안내 또는 확인 상태 | 1차 처리 |
|---|---|---|
| 캐릭터, 재화, 인벤토리 무게 | 관련 조회 안내 있음. 고유 식별자는 미확인 | 계정 별칭·서버·캐릭터를 앱에서 구분 |
| 보유 재료 | 목록 조회 안내 있음 | 위치·수량·품목 ID·완결 여부 검증 |
| 가방 단독 수량 | 미확인 | 확인한 위치만 가져오기 |
| 개인보관함 | 미확인 | 캐릭터별 가져오기 |
| 공용보관함 | 미확인 | 계정·서버별 한 곳만 저장 |
| 가공 현황 | 진행 상태 조회 안내 있음 | 레시피 상세 조회와 분리 |
| 가공 레시피와 시설별 시간 | 전체 자료 조회 미확인 | CSV·TSV·JSON 또는 화면 편집 |
| 교환·상점 가격, 요구량, 일·주 제한 및 잔여량 | 미확인 | 표 붙여넣기와 수동 이용 기록 |
| 공식 확률, 시도 수와 획득 이벤트 | 미확인 | 출처·조건·시도 수 직접 등록, 확인된 재고 차이 활용 |
| 이력·내보내기·부족량·시간·실측치 | 앱이 계산 | SQLite와 Rust에서 처리 |

## 2. 연결 경로와 로컬 API

[Windows 자동 연결 확인](WINDOWS_CLI_CHECK.txt) · [CLI 실행](windows-rust/src/cli/process.rs) · [상태와 명령 캐시](windows-rust/src/cli.rs) · [조회 형식 식별](windows-rust/src/cli/plan.rs)

- 공식 CLI 프로세스를 셸 없이 실행한다. 각 비ASCII 인수는 UTF-8 바이트를 표준 Base64로 인코딩한 후 `base64:`를 붙인다. 콘솔 창을 띄우지 않는다.
- 최대 12초, 최대 32 MiB의 UTF-8 JSON을 읽는다. stdout에 유효한 JSON이 없으면 `%LOCALAPPDATA%\MabinogiMobileCLI\last-response.json`에 한해 이전보다 새롭고 명령 실행 시간에 수정되었는지 확인한다. CLI 호출은 앱에서 직렬화한다.
- 상태 0은 연결, 5는 미연결이다. 원인 필드가 명시적일 때에만 게임과 옵션 상태를 구분한다. 4는 명세 재조회 및 한 번의 재시도를 수행한다.
- 현재 인식기는 `commands`에서 `readOnly`가 참이고 필수 인수가 없으며 `outputSchema`에 앱의 계정·서버·캐릭터·위치와 품목/수량 구조가 명시된 단일 명령만 지원한다. 모의 계약으로 검증한 범위이며 공식 명령어 명세를 가정하지 않는다. 버튼에서 받은 임의 문자열을 명령으로 실행하지 않는다.
- 보조 입력과 CLI는 동일한 재고 검증 및 SQLite 트랜잭션을 사용한다. 기존 DB에는 [CLI 출처 마이그레이션](windows-rust/migrations/002_cli_source.sql)을 적용한다.

~~~mermaid
flowchart LR
    G[공식 CLI] -->|status + capabilities| C[연결 상태와 명령 캐시]
    C --> B[가방·보관함 조회]
    B -->|확인된 읽기 전용 명령| R[재고 JSON]
    R --> V[위치와 수량 검증]
    F[파일 가져오기 또는 POST /api/sync] --> V
    V --> S[SQLite 스냅샷]
    S --> U[재고 화면과 CSV]
~~~

기존 [앱 입력 JSON Schema](examples/sync.schema.json)와 [가상 재고 예시](examples/sync.json)를 기준으로 `serde` 자료형을 설계한다. 아래는 앱이 받는 예시다.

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
| `GET /api/cli/capabilities` | 현재 연결된 공식 CLI의 명령 명세 |
| `POST /api/sync/cli` · `POST /api/sync/direct` | 연결 재확인 후 재고 조회 및 저장. 본문은 빈 JSON 객체 |
| `GET /api/session` | 캐릭터 목록, 최신 실행 번호, 직접 연결 사용 가능 여부 |
| `POST /api/sync/preview` · `POST /api/sync/csv` | JSON 검사 또는 CSV·TSV 파싱, 저장 전 미리보기 |
| `POST /api/sync` | AI 도구나 화면에서 전달한 JSON 저장. `character_id`, `run_id`, `status` 반환 |
| `POST /api/mcp/tools` | 설정한 MCP에서 모든 페이지의 도구 목록 및 제공된 스키마 수집 |
| `POST /api/shutdown` | JSON 객체 `{}`로 종료 요청, 진행 중인 요청 처리 후 서버 종료 |
| `POST /api/mcp/sync` | 기존 MCP 설정 전용 호환 경로. 자동 연결에서는 사용하지 않음 |
| `GET /api/inventory` · `GET /api/history` | 캐릭터 및 시점별 조회, 실행 이력 |
| `GET /api/inventory.csv` | 선택한 캐릭터의 재고와 위치별 조회 시각·출처·상태 내보내기 |

- 루프백 `127.0.0.1`에서 먼저 8000번으로 바인딩하고 사용 중이면 운영체제에 빈 포트를 요청한다. 실제 기본 주소는 데이터 폴더의 `endpoint.txt`에서 확인한다. 허용된 Host와 브라우저 Origin을 확인하고, 쓰기는 JSON만 받는다. 브라우저 외부 도구는 같은 Windows에서 직접 전송할 수 있다. 다른 PC와의 이동은 파일로 처리한다.
- 캐릭터 불일치, 숫자가 아닌 수량, 음수, 알 수 없는 위치는 거부한다. 같은 `request_id`와 같은 내용의 재시도는 기존 결과를 돌려준다. 내용이 다르면 충돌로 거부한다. 한 번의 저장은 트랜잭션 하나로 처리한다.
- 성공한 위치만 최신값에 반영한다. 응답은 요청 위치 기준 `ok`, `partial`, `failed`를 구분한다. 이전 정상값을 표시하면 시각과 경고를 붙인다. 미조회 위치가 있으면 확인분 소계만 제공한다.

## 3. SQLite ERD

1차에는 [초기화 SQL](windows-rust/migrations/001_inventory.sql)의 재고 테이블 7개를 사용한다.

~~~mermaid
erDiagram
    profiles ||--o{ characters : contains
    profiles ||--o{ locations : owns
    characters |o--o{ locations : personal
    characters ||--o{ sync_runs : requests
    sync_runs ||--o{ snapshots : captures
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

기존 버전의 데이터를 옮길 때는 CSV로 내보내고 새 앱의 미리보기에서 내용을 확인한다. 이전 이력까지 필요한 경우 원본 DB를 따로 보존한다.

## 4. Rust 프로젝트와 Windows 배포

~~~text
Cargo.toml · Cargo.lock · rust-toolchain.toml
.cargo/config.toml                   MSVC 타깃에만 정적 CRT 설정
.github/workflows/build-windows.yml  Windows 검증 후 아티팩트 업로드
.github/scripts/smoke-windows.ps1    단독 실행과 동기화 검증
windows-rust/
  Cargo.toml
  src/
    main.rs · server.rs     시작, 포트, 브라우저, 실행 잠금, 종료
    lib.rs · http.rs         앱 서비스와 Axum 라우팅
    cli.rs · cli/             공식 CLI 자동 연결, 명령 캐시와 재고 검증\n    connector.rs             구버전 MCP 호환 API
    inventory.rs · inventory/  검증, 트랜잭션 및 시점별 재고 조회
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

Mac에서는 프로젝트 루트에서 `cargo test`로 검증한다. MSVC 런타임의 정적 링크 설정을 타깃에만 적용한다. [Rust 링크 설정](https://doc.rust-lang.org/reference/linkage.html)

~~~toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
~~~

Windows 개발자 PowerShell에서 프로젝트 루트를 기준으로 실행한다.

~~~powershell
rustup target add x86_64-pc-windows-msvc
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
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
| 공용 중복과 이동 | 같은 계정·서버에서 A 가방 2개, B 가방 4개, 공용 10개, 개인은 모두 0개. 이후 공용에서 A로 3개 이동 | 캐릭터 전체 합산은 전후 16개, A 가방과 공용의 합은 전후 12개, 획득량은 0개 |
| 불완전하거나 늦은 응답 | 가방 5개 조회 성공 후 2개만 담긴 불완전 응답 수신. 이후 더 오래된 1개짜리 정상 기록 수신 | 최근 정상값 5개 유지. 이전 시점의 기록은 이력으로 보관 |
| 공통 하위 재료 | 두 상위 작업이 같은 중간재를 3개씩 사용. 중간재 재고 1개, 1회 산출 2개 | 필요량 6개에서 재고를 한 번 차감. 3회 가공하고 1개 남음 |
| 시설 병렬 처리 | 독립된 제련 30초 2회와 목공 50초 1회가 끝나면 조립 20초 1회 시작 | 순차 130초, 시설별 80초, 가상 동시 슬롯 3개에서 70초 |
| 실측 표본 누적 | 5회에 0개, 다음 3회에 4개 획득. 획득에 성공한 시도 횟수는 미입력 | 총 8회, 회당 0.5개. 성공 확률은 미표시 |

# 에린 수첩 · Windows x64 재고 관리

Windows 10/11 64비트용 로컬 앱입니다. 1차 버전은 가방·개인보관함·공용보관함의 재고, 캐릭터 선택, 검색, 이력, CSV 입출력과 공식 MCP 연동 경로를 지원합니다. 레시피·교환·상점·확률 통계는 후속 단계입니다.

## 실행 파일 받기

1. GitHub 저장소의 **Releases → 원하는 버전 → Assets**에서 **erin-notebook.exe**를 내려받습니다. 또는 **Actions → Build Windows x64 → 성공한 실행 → Artifacts → erin-notebook-windows-x64**의 압축을 풀어 사용합니다.
2. **erin-notebook.exe**를 실행합니다. 실행 PC에는 Python, Rust, SQLite 설치가 필요 없습니다. 앱에서 제공하는 재고 화면과 DB 기능은 게임 연결 없이도 사용할 수 있습니다.
3. 기본 브라우저에 재고 화면이 열립니다. 창을 닫은 경우 실행 파일을 다시 열면 같은 저장 폴더의 서버에 연결합니다. 사용을 마칠 때 오른쪽 위 **종료 → 종료**를 누르세요. 탭만 닫으면 서버는 계속 실행됩니다.

기본 주소는 `http://127.0.0.1:8000`입니다. 8000번을 쓸 수 없으면 운영체제가 비어 있는 포트를 선택합니다. **MCP 연결 → 주소 복사**에서 현재 `/api/sync` 전체 주소를 받을 수 있습니다. 실행할 때마다 포트가 달라질 수 있습니다.

| 실행 방식 | 데이터 폴더 |
|---|---|
| 기본값 | `%LOCALAPPDATA%\ErinNotebook` |
| `.\erin-notebook.exe --portable` | 실행 파일 옆 `data` |
| `--no-browser` | 브라우저 자동 열기만 생략하며 위 두 방식과 조합 가능 |

데이터 폴더에는 `erin.sqlite3`, 실행 잠금용 `server.lock`과 실행 중인 서버의 기본 주소를 담은 `endpoint.txt`가 있습니다. 종료 시 주소 파일을 지웁니다. 휴대용 모드에는 쓰기 가능한 폴더가 필요합니다. 백업은 **종료** 후 데이터 폴더를 복사하세요. 기본 모드와 휴대용 모드의 DB는 별개입니다.

## 첫 재고 저장

- 첫 화면의 예시 재고는 DB에 기록되지 않습니다. **재고 동기화 → JSON 가져오기**에서 [연습용 JSON](../examples/sync.json)을 선택하고 **미리보기 → 재고 저장**을 누르세요. 연습용 캐릭터의 철광석은 가방 60개, 개인 24개, 공용 16개로 총 100개입니다.
- **표 붙여넣기**에서 계정 별칭·서버·캐릭터를 지정하고 Excel이나 구글 시트의 열 제목까지 복사하세요. CSV·TSV 파일도 선택할 수 있습니다. 열 제목은 `아이템명`과 하나 이상의 `가방`, `개인보관함`, `공용보관함`입니다. 수량이 없는 칸은 0을 넣으세요. 미조회 위치는 열 전체를 빼거나 비워 두세요.
- **저장하면 입력한 위치의 재고 전체가 교체됩니다.** 한 품목만 전달하면 그 위치의 나머지 품목이 사라집니다. 위쪽 카드로 위치를 필터링하고, **동기화 기록**에서 이전 시각을 선택해 당시 수량을 확인할 수 있습니다.
- 같은 계정 별칭과 서버의 공용보관함은 캐릭터 간에 한 번만 저장됩니다. 가방과 개인보관함은 캐릭터별로 구분합니다. 같은 아이템의 여러 묶음은 합산합니다. 공식 ID가 있으면 항상 동일한 `external_id`를 문자열로 보내세요.
- **CSV 내보내기**는 선택한 캐릭터의 전체 재고를 한글 UTF-8 BOM, CRLF로 저장합니다. 재가져오기는 새 조회 기록을 추가합니다. 수량 전체가 비어 있는 새 위치를 기록하려면 JSON에 `"complete": true, "items": []`를 명시하세요.

## AI 도구에서 JSON 보내기

앱과 같은 Windows PC의 AI 도구가 공식 커넥터로 확인한 재고를 [앱 JSON 규격](../examples/sync.schema.json)에 맞춰 `POST /api/sync`로 전송합니다. 헤더는 `Content-Type: application/json`이며 본문은 최대 32 MiB입니다. 다른 PC에서 조회한 경우 JSON을 파일로 옮겨서 가져옵니다. 외부 접속을 위해 방화벽을 열 필요가 없습니다.

~~~json
{
  "account": "계정 별칭",
  "server": "예시 서버",
  "character": "예시 캐릭터",
  "source": "mcp",
  "locations": {
    "bag": {"complete": true, "items": [{"name": "철광석", "qty": 10}]},
    "personal": {"complete": false, "error": "조회 미완료"}
  }
}
~~~

위 예시는 가방만 교체하고 개인보관함은 실패를 기록하며 공용보관함은 그대로 둡니다. 위치 키는 `bag`, `personal`, `shared`입니다. 모든 페이지를 확인한 위치에만 `complete: true`를 지정하세요. 합산된 수량만 알 때는 위치를 추정하지 마세요. 마지막 정상 조회가 없는 위치는 미조회로 표시하며 소계만 보여 줍니다.

선택 필드 `captured_at`에는 시간대를 포함한 조회 시각을 넣습니다. 생략하면 수신 시각을 사용합니다. 이전 시각의 자료를 뒤늦게 보내도 최신 조회를 덮어쓰지 않습니다. `request_id`는 한 번의 조회마다 고유하게 만드세요. 같은 ID와 내용으로 재시도하면 이력이 중복되지 않습니다. 응답의 `status`는 전송한 위치 기준으로 `ok`, `partial`, `failed`입니다.

소스에 포함된 [선택 사항인 PowerShell 전송 도구](send-sync.ps1)는 주소 파일에서 포트를 읽습니다. 프로젝트 루트에서 실행하세요.

~~~powershell
.\windows-rust\send-sync.ps1 -Path .\examples\sync.json
~~~

휴대용 모드에서는 주소 파일을 직접 지정합니다.

~~~powershell
.\windows-rust\send-sync.ps1 -Path .\inventory.json -EndpointFile 'C:\에린 수첩\data\endpoint.txt'
~~~

## 공식 커넥터에 직접 연결하기

현재 실제 게임의 툴 이름과 응답 필드는 미확인입니다. [Windows 확인 요청문](../WINDOWS_MCP_CHECK.txt)을 공식 커넥터에 연결된 AI 도구에 붙여넣어 확인합니다. 토큰, 인증 헤더, 사용자 경로, 실계정 식별값은 공유하지 마세요.

공식 등록 정보와 조회 권한을 확인한 경우에만 데이터 폴더에 `connector.json`을 작성합니다. 이 설정은 로컬 프로세스를 시작할 수 있으므로 직접 확인한 공식 설정만 사용하세요. 웹 요청으로 실행 파일이나 도구명을 변경할 수 없습니다.

| 등록 방식 | 목록 조회에 필요한 설정 |
|---|---|
| 표준 입출력 | `transport`를 `stdio`로 지정하고 `command`에 공식 실행 파일의 절대 경로, `args`에 등록된 인수 배열을 넣습니다. |
| 같은 PC의 Streamable HTTP | `transport`를 `streamable-http`로 지정하고 `url`에 등록된 루프백 HTTP 주소를 넣습니다. |

**MCP 연결 → 도구 명세 다운로드**는 `tools/list`의 모든 페이지를 모아 `mcp-tools.json`으로 저장합니다. 제공된 입력·출력 스키마와 읽기 전용 표시를 확인하세요. 출력 스키마는 서버에서 생략할 수 있습니다.

직접 동기화에는 추가로 루트의 `account`, `server`, `character`와 `inventory` 아래 위치별 매핑이 필요합니다. 아래는 구조 설명용 가상 매핑입니다. 공식 툴 이름은 확인 뒤 설정합니다.

~~~json
{
  "account": "계정 별칭",
  "server": "예시 서버",
  "character": "예시 캐릭터",
  "inventory": {
    "bag": {
      "tool": "example_only",
      "arguments": {},
      "server": "actor.world",
      "character": "actor.name",
      "complete": "finished",
      "items": "data.pouch",
      "name": "label",
      "qty": "count",
      "external_id": "key"
    }
  }
}
~~~

위 필드를 전송 방식 설정과 같은 최상위 객체에 추가합니다. `name`, `qty`와 선택적인 `external_id`, `variant` 경로는 각 품목을 기준으로 합니다. 나머지 응답 경로는 결과 객체를 기준으로 하며 점으로 하위 키를 구분합니다. 응답은 구조화된 JSON 또는 텍스트 블록 하나에 담긴 JSON이어야 합니다.

- 직접 조회는 설정된 도구와 서버·캐릭터가 일치하고 `readOnlyHint: true`가 명시되며 `destructiveHint: true`가 없는 경우에 사용합니다. 위치별로 같은 조회의 같은 배열을 반복 지정할 수 없습니다.
- 직접 조회 시 한 위치라도 완결되지 않거나 후속 페이지가 있으면 저장을 중단합니다. 추가 인증, 별도 프로토콜, 미지원 응답 형식이 필요한 경우 AI 도구에서 확인한 전체 JSON을 사용하세요.
- 앱은 로컬 호스트와 브라우저 출처를 확인합니다. 동일 PC에 있는 프로그램은 로컬 API를 호출할 수 있습니다. 신뢰하는 개인 PC에서 사용하세요.

## GitHub에서 빌드와 릴리스 발행하기

소스 ZIP으로 저장소를 만들 때는 압축을 푼 폴더의 **내용**을 루트에 넣습니다. 숨김 폴더 `.cargo`와 `.github`도 포함하세요. `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`과 `windows-rust`, `examples` 폴더가 그 옆에 있어야 합니다. 개인 설정과 재고 파일은 제외하세요.

| 실행 조건 | 검증된 Windows 아티팩트 | GitHub Releases |
|---|---|---|
| 브랜치 푸시 또는 PR | 업로드 | 발행 안 함 |
| 태그 푸시 | 업로드 | 해당 태그로 발행 |
| **Actions → Build Windows x64 → Run workflow**에서 브랜치 선택 | 업로드 | 빌드한 커밋에 `build-실행ID-시도번호` 태그를 만들어 발행 |
| 태그를 대상으로 수동 실행 | 업로드 | 선택한 태그로 발행 |

수동 실행 메뉴를 사용하려면 기본 브랜치에 워크플로가 있어야 합니다. 발행 작업만 저장소 콘텐츠 쓰기 권한을 요청하며 저장소 정책에서 허용해야 합니다. 별도 개인 토큰을 등록할 필요가 없습니다. 이 과정은 GitHub 러너에서 진행합니다.

원하는 버전을 태그로 지정하려면 배포할 커밋을 체크아웃한 뒤 새 태그를 푸시합니다.

~~~bash
git tag v0.1.0
git push origin v0.1.0
~~~

워크플로가 테스트한 파일의 SHA-256을 아티팩트 다운로드 후 다시 확인합니다. 새 릴리스 본문에 커밋과 SHA-256이 표시됩니다. 기존 릴리스에 실행 파일이 없으면 추가하고, 동일한 파일이 있으면 유지합니다. 같은 태그에 다른 파일이 있거나 빌드 중에 태그가 이동했다면 발행을 중지합니다. 이 경우 배포할 커밋에 새 태그를 사용하세요.

## 개발 및 빌드

저장소 루트에서 Mac은 `cargo test`를 실행합니다. 전역 타깃을 지정하지 않습니다. 전용 [Windows 워크플로](../.github/workflows/build-windows.yml)는 `windows-latest`에서 테스트, 릴리스 빌드, 휴대용 모드 실행 검사를 통과한 경우에만 실행 파일을 업로드합니다.

Windows 빌드 도구가 준비된 개발 PC에서는 아래 명령을 사용합니다.

~~~powershell
rustup target add x86_64-pc-windows-msvc
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc --bin erin-notebook
~~~

빌드 결과는 `target\x86_64-pc-windows-msvc\release\erin-notebook.exe`입니다. `.cargo/config.toml`은 해당 타깃에만 정적 CRT 링크를 지정합니다. SQLite는 `rusqlite`의 `bundled`로, 화면은 `rust-embed`로 포함됩니다. [ERD와 API 목록](../RUST_WINDOWS_DESIGN.md)도 참고하세요.

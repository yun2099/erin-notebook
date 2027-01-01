# 에린 수첩 v0.2.1

마비노기 모바일의 가방·개인보관함·공용보관함을 관리하는 Windows 10/11 x64용 로컬 앱입니다. Rust 서버, 브라우저 화면, SQLite가 `erin-notebook.exe` 하나에 들어갑니다.

## 실행

[Windows x64 실행 파일 다운로드](https://github.com/yun2099/erin-notebook/releases/latest/download/erin-notebook.exe) · [버전별 릴리스](https://github.com/yun2099/erin-notebook/releases)

다운로드한 `erin-notebook.exe`를 더블클릭하면 기본 브라우저에서 재고 화면이 열립니다. 사용을 마치면 화면 오른쪽 위 **종료**를 누릅니다.

- 기본 주소는 `http://127.0.0.1:8000`입니다. 포트 사용 중에는 자동으로 빈 포트로 변경합니다. **가져오기 → JSON 가져오기 → 로컬 전송 주소 → 주소 복사**에서 실제 전송 주소를 확인할 수 있습니다.
- 기본 DB는 `%LOCALAPPDATA%\ErinNotebook\erin.sqlite3`입니다. `--portable`로 실행하면 실행 파일 옆 `data` 폴더에 저장합니다.
- **가져오기 → JSON 가져오기**에서 [연습용 재고](examples/sync.json)를 불러오거나 **가져오기 → CSV · 표 붙여넣기**에서 Excel 표를 붙여 넣을 수 있습니다. 저장하면 입력한 위치의 전체 목록을 교체합니다.
- 공용보관함은 계정 별칭과 서버 단위로 공유합니다. 조회 이력을 저장하고 선택한 캐릭터의 재고를 한글 CSV로 내보냅니다.

## 공식 AI 커넥터 자동 연결

1. 게임에 접속하고 **환경 설정 → 게임 → AI 제어 → AI 커넥터**를 켭니다. [넥슨 사용 안내](https://mabinogimobile.nexon.com/Info/Guide/3545322)
2. 같은 Windows PC에서 에린 수첩을 실행합니다. 앱이 `MabinogiMobile_CLI.exe`를 찾아 `status`와 `capabilities`를 호출합니다. 별도 AI 도구나 연결 설정 파일이 필요하지 않습니다.
3. 상단의 **공식 CLI 연결됨**을 누르면 지원 명령과 재고 동기화 가능 여부를 확인할 수 있습니다. **재고 응답 형식 확인 대기**일 때는 기존 재고를 유지하며 아래 방법으로 명세와 응답을 확인할 수 있습니다.

## CLI 명세와 조회 결과 받기

**CLI 묶음 받기 → 원하는 명령 선택 → cli-bundle.json 받기**를 누르세요. 공식 명세에서 조회 전용으로 확인되고, 앱이 지원하는 주제에 속하며, 인수 없이 실행할 수 있는 명령만 표시합니다. 처음에는 가능한 항목이 모두 선택됩니다. **전체 해제**하면 개별 조회 없이 명세와 제외 사유만 받습니다.

`cli-bundle.json`에는 명령 명세, 선택한 조회의 원본 JSON 응답, 실패 및 제외 사유가 들어갑니다. 묶음을 받아도 재고 DB는 변경되지 않습니다. **공유 전 파일을 열어 계정·캐릭터 식별값, 인증 정보, 실제 보유량 등 민감한 내용을 삭제하세요.**

| 화면 버튼 | v0.2.1 동작 | 향후 범위 |
|---|---|---|
| **재고 동기화** | 명세와 응답이 앱의 재고 형식에 맞는 경우에만 위치별 재고를 SQLite에 저장 | 공식 응답 확인 후 가방·개인·공용보관함 지원 확대와 골드 반영 |
| **마스터 데이터 1회 수집** | 수집 범위 안내와 **CLI 묶음 받기** 열기 | 조회 가능 여부를 확인한 뒤 가공 레시피, 물물교환 조건, 골드 상점 가격·한도 등록 |

실제 게임에서 제공하는 명령명과 응답 형식은 Windows의 공식 CLI 명세와 조회 결과로 확인해야 합니다.

[실행 및 연동 안내](windows-rust/README.md) · [Windows에서 확인할 항목](WINDOWS_CLI_CHECK.txt) · [JSON 규격](examples/sync.schema.json) · [설계 및 ERD](RUST_WINDOWS_DESIGN.md)

## Windows 배포

[빌드 워크플로](.github/workflows/build-windows.yml)는 브랜치 푸시와 PR에서 Windows 테스트, 빌드, 단독 실행을 확인하고 `erin-notebook-windows-x64` 아티팩트를 올립니다. 태그를 푸시하거나 **Actions → Build Windows x64 → Run workflow**를 실행하면 같은 `erin-notebook.exe`를 GitHub Releases에도 올립니다. 브랜치에서 수동으로 발행하면 빌드한 커밋에 `build-실행ID-시도번호` 태그가 생성됩니다.

Mac에서는 프로젝트 루트에서 `cargo test --locked`를 실행하세요. Windows 타깃은 빌드할 때 명시합니다. [태그 발행과 빌드 방법](windows-rust/README.md#github에서-빌드와-릴리스-발행하기)

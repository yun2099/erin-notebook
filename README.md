# 에린 수첩 v0.2.2

마비노기 모바일의 가방·개인보관함·공용보관함을 관리하는 Windows 10/11 x64용 로컬 앱입니다. Rust 서버, 브라우저 화면, SQLite가 `erin-notebook.exe` 하나에 들어갑니다.

## 실행

[Windows x64 실행 파일 다운로드](https://github.com/yun2099/erin-notebook/releases/latest/download/erin-notebook.exe) · [버전별 릴리스](https://github.com/yun2099/erin-notebook/releases)

다운로드한 `erin-notebook.exe`를 더블클릭하면 기본 브라우저에서 재고 화면이 열립니다. 사용을 마치면 화면 오른쪽 위 **종료**를 누릅니다.

- 기본 주소는 `http://127.0.0.1:8000`입니다. 포트 사용 중에는 자동으로 빈 포트로 변경합니다. **가져오기 → JSON 가져오기 → 로컬 전송 주소 → 주소 복사**에서 실제 전송 주소를 확인할 수 있습니다.
- 기본 DB는 `%LOCALAPPDATA%\ErinNotebook\erin.sqlite3`입니다. `--portable`로 실행하면 실행 파일 옆 `data` 폴더에 저장합니다.
- **가져오기 → JSON 가져오기**에서 [연습용 재고](examples/sync.json)를 불러오거나 **가져오기 → CSV · 표 붙여넣기**에서 Excel 표를 붙여 넣을 수 있습니다. 저장하면 입력한 위치의 전체 목록을 교체합니다.
- 공용보관함은 계정 별칭과 서버 단위로 공유합니다. 조회 이력을 저장하고 선택한 캐릭터의 재고를 한글 CSV로 내보냅니다.

## 공식 AI 커넥터로 재고와 골드 조회

1. 게임에 접속하고 **환경 설정 → 게임 → AI 제어 → AI 커넥터**를 켭니다. [넥슨 사용 안내](https://mabinogimobile.nexon.com/Info/Guide/3545322)
2. 같은 Windows PC에서 에린 수첩을 실행합니다. 앱이 공식 `MabinogiMobile_CLI.exe`의 `status`와 `capabilities`를 확인합니다. 상단 **공식 CLI 연결됨**을 누르면 명령 명세를 볼 수 있습니다.
3. 처음에는 **재고 동기화 → 재고 저장 대상**에서 계정 별칭·서버·캐릭터를 입력하고 **이 대상으로 동기화**를 누릅니다. 이후에는 선택된 프로필에 바로 저장합니다. 게임 캐릭터를 바꾸면 먼저 앱의 저장 대상도 변경하세요.
4. 가방·개인보관함·공용보관함의 수량과 **보유 골드**의 조회 시각을 확인합니다. 재고는 `get_items`, 골드는 `get_currencies`로 조회합니다. `get_inventory`는 가방 무게를 알려 줍니다. 골드를 확인하지 못하면 이전 금액과 시각을 유지합니다.

**실제 게임 응답은 아직 검증 전입니다.** 확인한 Windows 명세에 따라 `get_items`를 인수 없이 호출하면 세 위치의 소모품·재료 전체가 온다고 가정합니다. 장비·의상·펫은 범위에서 빠집니다. 위치별 목록을 교체하므로 첫 동기화 전에는 **CLI 묶음 받기**로 조회한 수량을 게임과 대조하세요. 기존 DB와 분리해 시험하려면 빈 폴더에 실행 파일만 두고 `erin-notebook.exe --portable`로 실행합니다. [Windows 검증 순서](WINDOWS_CLI_CHECK.txt)

## 제작·가공 목록 저장

**마스터 데이터 1회 수집**을 눌러 저장된 목록을 엽니다. 창 안의 **마스터 데이터 1회 수집**을 누르면 재고와 별도로 로컬 DB를 갱신합니다. **제작**과 **가공** 탭에서 산출물·재료를 검색할 수 있습니다. 목록은 같은 DB의 모든 프로필이 공유합니다. 명세에 따라 제작·가공도 필터 본문을 생략해 현재 보이는 전체 목록을 요청합니다.

- `get_craftable_items`는 제작 1회에 필요한 전체 재료, 산출량, 수집 시점의 성공률 등을 제공합니다.
- `get_alterable_items`는 가공 1회 산출량과 **수집 당시 부족한 재료만** 제공합니다. 전체 투입량, 기본 가공 시간, 물물교환·골드 상점의 가격과 한도는 확인한 명세만으로 계산할 수 없습니다.

## CLI 명세와 조회 결과 받기

**CLI 묶음 받기 → 명령 선택 → cli-bundle.json 받기**로 원본 명세와 조회 응답, 제외 사유를 받습니다. 확인한 명세 31개 중 조회 8개를 지원하고 23개를 제외합니다. 실제 목록은 CLI 버전에 따라 달라질 수 있습니다. **전체 해제**하면 개별 조회를 생략합니다. 묶음 다운로드로 DB가 바뀌지 않습니다.

**공유용 사본에서 계정·캐릭터 식별값, 인증 정보, 경로, 실제 보유량을 삭제하세요.** 앱은 게임 내 제작·가공·채집·거래를 실행하지 않습니다.

[실행 및 연동 안내](windows-rust/README.md) · [Windows에서 확인할 항목](WINDOWS_CLI_CHECK.txt) · [JSON 규격](examples/sync.schema.json) · [설계 및 ERD](RUST_WINDOWS_DESIGN.md)

## Windows 배포

[빌드 워크플로](.github/workflows/build-windows.yml)는 브랜치 푸시와 PR에서 Windows 테스트, 빌드, 단독 실행을 확인하고 `erin-notebook-windows-x64` 아티팩트를 올립니다. 태그를 푸시하거나 **Actions → Build Windows x64 → Run workflow**를 실행하면 같은 `erin-notebook.exe`를 GitHub Releases에도 올립니다. 브랜치에서 수동으로 발행하면 빌드한 커밋에 `build-실행ID-시도번호` 태그가 생성됩니다.

Mac에서는 프로젝트 루트에서 `cargo test --locked`를 실행하세요. Windows 타깃은 빌드할 때 명시합니다. [태그 발행과 빌드 방법](windows-rust/README.md#github에서-빌드와-릴리스-발행하기)

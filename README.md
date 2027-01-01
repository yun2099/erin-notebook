# 에린 수첩

마비노기 모바일의 가방·개인보관함·공용보관함을 관리하는 Windows 10/11 x64용 로컬 앱입니다. Rust 서버, 브라우저 화면, SQLite가 `erin-notebook.exe` 하나에 들어갑니다.

## 실행

[Windows x64 실행 파일 다운로드](https://github.com/yun2099/erin-notebook/releases/latest/download/erin-notebook.exe) · [버전별 릴리스](https://github.com/yun2099/erin-notebook/releases)

다운로드한 `erin-notebook.exe`를 더블클릭하면 기본 브라우저에서 재고 화면이 열립니다. 사용을 마치면 화면 오른쪽 위 **종료**를 누릅니다.

- 기본 주소는 `http://127.0.0.1:8000`입니다. 포트 사용 중에는 자동으로 빈 포트로 변경합니다. **가져오기 → 로컬 전송 주소 → 주소 복사**에서 실제 전송 주소를 확인할 수 있습니다.
- 기본 DB는 `%LOCALAPPDATA%\ErinNotebook\erin.sqlite3`입니다. `--portable`로 실행하면 실행 파일 옆 `data` 폴더에 저장합니다.
- 보조 기능인 **가져오기 → JSON 가져오기**에서 [연습용 재고](examples/sync.json)를 불러오거나 Excel 표를 붙여 넣어 시작할 수 있습니다. 저장하면 입력한 위치의 전체 목록을 교체합니다.
- 공용보관함은 계정 별칭과 서버 단위로 공유합니다. 조회 이력을 저장하고 선택한 캐릭터의 재고를 한글 CSV로 내보냅니다.

## 공식 AI 커넥터 자동 연결

1. 게임에 접속하고 **환경 설정 → 게임 → AI 제어 → AI 커넥터**를 켭니다. [넥슨 사용 안내](https://mabinogimobile.nexon.com/Info/Guide/3545322)
2. 같은 Windows PC에서 에린 수첩을 실행합니다. 앱이 `MabinogiMobile_CLI.exe`를 찾아 `status`와 `capabilities`를 직접 호출합니다. 별도 AI 도구나 연결 설정 파일이 필요하지 않습니다.
3. 상단 상태 배지에서 연결 상태와 조회 가능 여부를 확인합니다. 지원되는 조회 형식이면 **가방·보관함 조회**를 한 번 눌러 SQLite에 저장합니다.

**v0.2.0 지원 범위** · 자동 연결과 명령 목록 조회를 구현했습니다. 실제 게임의 재고 명령과 응답 형식은 확인 중입니다. 앱이 형식을 인식하지 못하면 조회 대기로 표시하고 저장된 재고를 유지합니다. 상태 배지의 **명령 명세 보기**와 **JSON 파일 받기**에서 지원 명령을 확인할 수 있습니다. 개인 정보가 포함된 파일은 공개 저장소에 올리지 마세요.

[실행 및 연동 안내](windows-rust/README.md) · [Windows에서 확인할 항목](WINDOWS_CLI_CHECK.txt) · [JSON 규격](examples/sync.schema.json) · [설계 및 ERD](RUST_WINDOWS_DESIGN.md)

## Windows 배포

[빌드 워크플로](.github/workflows/build-windows.yml)는 브랜치 푸시와 PR에서 Windows 테스트, 빌드, 단독 실행을 확인하고 `erin-notebook-windows-x64` 아티팩트를 올립니다. 태그를 푸시하거나 **Actions → Build Windows x64 → Run workflow**를 실행하면 같은 `erin-notebook.exe`를 GitHub Releases에도 올립니다. 브랜치에서 수동으로 발행하면 빌드한 커밋에 `build-실행ID-시도번호` 태그가 생성됩니다.

Mac에서는 프로젝트 루트에서 `cargo test`를 실행하세요. Windows 타깃은 빌드할 때 명시합니다. [태그 발행과 빌드 방법](windows-rust/README.md#github에서-빌드와-릴리스-발행하기)

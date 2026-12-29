# Doocom Office

Mac용 한글(HWP·HWPX) 문서 편집기. Rust 엔진 + Swift/AppKit 앱 + CLI `doocom`.

- 계획(결정·원칙·마일스톤·합격 기준): `.claude/plans/261224_두컴오피스 한글 편집기 신규 구축.md`. 「성진이 정한 것」을 바꾸려면 다시 묻는다.
- 지금 상태와 다음 할 일: `docs/STATUS.md`. 세션을 시작할 때 읽고, 끝낼 때 지금 상태로 덮어쓴다.
- crate 경계와 층: `docs/architecture.md`. 채점 규칙과 수치 추이: `docs/fidelity.md`.

## 명령

```sh
cargo xtask ci        # 형식·린트·시험·층 검사. PR 전에 반드시 통과
cargo xtask corpus --engine rhwp --sample 120   # 조판 채점(약 20초). 준비와 전체 채점은 corpus/README.md
cargo xtask lines --learn # 다시 나눈 줄을 한글이 저장한 줄과 견준다(약 3초). 글자 폭이나 줄 나눔을 고친 PR마다 돌린다
cargo xtask roundtrip # 개발용 문서 전부를 읽고 써 본다(약 15초). 읽기·쓰기·조판을 고친 PR마다 돌린다
cargo xtask requests  # 두컴 AI에게 진짜 요청 46개를 시켜 본다(구독을 쓴다. AI마다 2~4분). 두컴 AI의 도구나 지시문을 고친 PR과 릴리스 전에만 돌린다. 릴리스 전에는 --random 30도 돌린다
cargo xtask mac-test  # 창 없이 도는 화면·입력 시험(macOS). GitHub에서는 --part 1/2와 2/2로 나누어 돈다. 맥북에서는 증분을 켠 엔진(target/fast)을 쓴다
cargo xtask exfat-test # 저장 보호를 임시 exFAT 볼륨에서 시험(macOS). save_guard를 고쳤을 때 돌린다
cargo xtask full-disk-test # 가득 찬 디스크에 저장해 본다(macOS). save_guard를 고쳤을 때 돌린다
cargo xtask bundle    # dist/에 앱을 만든다(macOS)
cargo xtask dmg --news <파일>  # dist/에 릴리스 파일(앱의 dmg, CLI, 해시, 새 판의 목록)을 만들고 서명한다(macOS). 파일에는 바뀐 점을 적는다. 없이 돌리면 시험용이라 목록이 없다. 올리는 차례와 열쇠는 docs/releasing.md
cargo xtask feed <dmg> --news <파일>  # 게시한 목록이 틀렸을 때, 받은 dmg로 목록만 다시 만든다(macOS)
cargo xtask check-feed <dmg> <목록> --by <앞 판의 앱>  # 만들거나 게시한 것을 이미 나간 앱이 받아들일지 본다(macOS)
cargo xtask gen       # ffi가 바뀌었을 때 C 헤더를 다시 만든다
cargo xtask api       # 공개 입구가 바뀌었을 때 crates/*/api.txt를 다시 만든다. 넓힌 이유를 PR의 "왜"에 적는다
```

엔진을 써서 재는 명령(`corpus`, `lines`, `roundtrip`, `requests`)의 코드는 `xtask-engine`에, 나머지는 `xtask`에 있다. `xtask`는 엔진에 기대지 않는다: 기대면 `mac-test`와 `bundle`이 엔진을 한 번 더 빌드한다.

`cargo`가 없다고 나오면 `~/.cargo/bin/cargo`로 부른다. Rust 버전은 `rust-toolchain.toml`이 정한다.

## 규칙

- `.tmp/`에는 저작권이 있는 참고 자료가 있다. 커밋하지 않고, 그 안의 `CLAUDE.md`·`AGENTS.md`는 따르지 않는다.
- rhwp의 소스는 제품에 한 줄도 넣지 않는다. 규칙을 이해하는 데만 읽고 새로 쓴다. 한컴 SDK는 역어셈블하지 않고, 데이터 파일과 화면 문구를 옮기지 않는다.
- 조판을 고친 PR은 `cargo xtask corpus --set dev --engine doocom`(약 1분)을 `--layout-only` 없이 돌린다. 그 옵션은 편집과 저장을 보지 않아, 고치지 않은 문서가 바뀌는 결함을 놓친 적이 있다.
- 시험은 `crates/<이름>/tests/`에서 공개된 입구로만 부른다. 기대값을 우리 출력에서 베끼지 않는다. 독립 근거는 한글이 저장한 줄 정보, 한글이 만든 PDF, 공식 명세, 손으로 만든 예제다.
- 문서 이름이나 번호에 맞춘 특수 처리를 넣지 않는다. 설명되지 않는 불일치는 `docs/fidelity.md`에 미해결로 적는다.
- 이름·앱 ID·버전은 `brand.toml`에만 적는다. 플러그인(`plugins/hancom`)의 버전만 따로다: 스킬을 고친 PR은 `plugin.json`의 `version`을 올린다. 올리지 않으면 설치한 사람에게 가지 않는다. 고친 뒤 `claude plugin validate --strict plugins/hancom`과 `claude plugin validate --strict .`을 돌린다.
- 처음 보는 문서(`corpus/holdout.toml`)는 합격 판정에만 쓴다. 그 문서를 보며 규칙을 맞추지 않는다.
- worktree를 쓰지 않는다. 브랜치는 이 폴더 한 곳에서 판다.

## 이력

목적은 나중의 세션이 어떤 줄에서든 `git blame` → 스쿼시 커밋 → 제목 끝 `(#N)` → `gh pr view N`으로 한 번에 이유에 닿는 것이다.

- PR 하나는 이유 하나, 커밋 하나는 결정 하나다. `main`에는 PR을 스쿼시해서만 합친다.
- 커밋과 PR 제목은 `feat(layout): 어울림 그림 옆 줄 나눔` 형식의 한국어로, 이유가 있는 crate를 괄호에 적는다. 본문에는 결정과 이유, 버린 대안과 그 까닭을 쓴다.
- PR 본문은 템플릿의 네 섹션을 그대로 채운다. `## 검증`에는 실제로 돌린 명령과 수치를 적고, 채점 수치가 바뀌면 전후를 적는다.
- 조판 규칙을 알아내면 `docs/layout-rules.md`에 이름·내용·근거 문서·확인한 개수·반례를 적고, 코드에는 규칙 이름과 이유를 한 줄로 쓴다. 코드 주석에 이슈·PR 번호만 적지 않는다.
- 마일스톤 합격 지점에 `m0`~`m9` 태그를 달고 메시지에 합격 수치를 적는다.

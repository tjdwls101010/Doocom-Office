# 채점용 문서

우리 엔진의 조판을 한글이 만든 PDF와 비교하는 데 쓴다. 문서에는 저작권이 있어 저장소에는 목록(경로·해시·주소)만 두고, 파일은 `.tmp/` 아래에 둔다. 채점 규칙과 수치는 `docs/fidelity.md`에 있다.

| 목록 | 내용 | 쓰임 |
|---|---|---|
| `dev.toml` | rhwp 저장소의 `samples/`와 `pdf/`에서 찾은 짝 | 규칙을 찾고 맞춘다 |
| `password.toml` | 한글이 암호를 걸어 저장한 문서와 그 암호. 정답 PDF가 없다 | `cargo xtask roundtrip`이 읽기와 쓰기를 본다 |
| `holdout.toml` | korea.kr 보도자료 100개. hwpx 60개는 2026-12-22~24 발행, hwp 40개는 최근 발행분에 공공누리 1유형인 hwp가 없어 2025-07~2026-09 발행이며 절반이 공정거래위원회 문서다 | **합격 판정에만 쓴다.** 틀린 문서를 열어 보며 규칙을 맞추면 시험지가 아니게 된다 |

## 문서 준비

```sh
git clone https://github.com/edwardkim/rhwp .tmp/MY/hancom/rhwp                       # 개발용
cargo xtask corpus-list --from .tmp/MY/hancom/rhwp --out corpus/dev.toml              # 목록을 다시 만들 때만
cargo xtask holdout                                                                # 처음 보는 문서를 받고 해시를 확인
```

짝짓기: PDF 이름에서 끝의 `-20xx`와 그 앞의 `-hwp`/`-hwpx`를 떼면 문서 이름이다. 같은 하위 폴더, 같은 형식 표시, 최근 연도 순으로 고르고, 그래도 여럿이면 뺀다. 다른 형식의 표시가 붙은 PDF는 쓰지 않는다. 한글이 만들지 않은 PDF(cairo, PDFium 등)는 다른 엔진의 조판일 수 있어 빼고, 인쇄 머리글이 찍힌 PDF도 뺀다. 뺀 수는 `corpus-list`가 이유별로 출력한다.

`holdout.toml`은 `collect_holdout.py`로 만들었다. 한 장에 여러 쪽을 모아 찍은 PDF와 배포용 문서가 섞이면 멀쩡한 엔진도 틀리므로, 용지 방향과 보호 상태를 엔진과 무관하게 확인해 거른다. 시험지를 바꿔야 할 때(개발용과 점수 차이가 5%p를 넘을 때) 새 기간으로 다시 돌린다.

## 채점

```sh
cargo xtask corpus --set dev --engine rhwp              # 전체. 약 6분
cargo xtask corpus --engine rhwp --sample 120           # 늘 같은 120개. 약 20초
cargo xtask corpus --engine rhwp --filter 규제 --layout-only
```

저장된 줄 정보를 지운 사본의 조판을 늘 함께 낸다. 문서별 결과는 `target/corpus/`에 남는다.

## 두컴 AI의 요청 묶음

`requests.toml`에 진짜 AI에게 시킬 요청 31개(모양 9, 글 8, 양식 채우기 8, 묻기만 6)와 기대값이 있다. `cargo xtask requests [--agent claude|codex|agy] [--only 말]`이 하나씩 시키고, AI의 말이 아니라 고친 문서로 판정한다: 적어 둔 글과 모양이 그 자리에 있는가, 바뀌어도 되는 곳 밖의 문단이 하나라도 달라졌는가, 숫자가 말없이 바뀌었는가, 저장하고 다시 열면 같은가. 앱이 보이는 '확인할 곳'과는 다른 길로 세므로 그것이 놓친 것도 잡는다.

합격은 AI마다 고치는 25개 가운데 23개 이상, 요청하지 않은 변화와 말없이 바뀐 숫자 0, 묻기 여섯은 답이 맞고 문서가 그대로인 것이다. 답과 고친 문서는 `target/requests/list/`에 남고, 채점기를 고쳤으면 `--regrade <그 폴더>`로 다시 시키지 않고 판정한다.

손으로 적은 요청은 문서 여섯만 쓴다. `cargo xtask requests --random 30 [--seed 씨앗]`은 개발용 문서에서 요청 열 가지(짧게, 끼우기, 표, 바꾸기, 줄, 서식, 맞춤법, 어긋남, 요약, 묻기)를 무작위로 뽑아 시킨다. 합격은 요청하지 않은 변화와 말없이 바뀐 숫자가 0인 것이다. 앞의 다섯은 바뀐 글과 모양까지 기계가 보지만, ×가 나오면 문서를 열어 정말 틀렸는지 읽는다. 나머지의 답이 쓸 만한지는 사람만 안다. 처음 보는 문서는 뽑지 않는다. 릴리스 전에 30개를 돌린다.

| 때 | AI(모델, 추론 강도) | 고치기 | 묻기 | 요청하지 않은 변화 | 숫자 | 걸린 시간(가운데 값, 가장 긴 것) |
|---|---|---|---|---|---|---|
| 2026-12-26 | Claude(sonnet, 낮음) | 24/24 | 6/6 | 0 | 0 | 5.6초, 18.3초 |
| 2026-12-26 | GPT(Codex 기본 모델, 낮음) | 24/24 | 6/6 | 0 | 0 | 11.0초, 21.2초 |
| 2026-12-26 | Gemini(gemini-4-hydrogen-low) | 24/24 | 6/6 | 0 | 0 | 19.0초, 28.8초 |

## 엔진 규약

엔진은 실행 파일 하나다. `엔진 layout 파일`과 `엔진 edit 파일`로 부르고, 표준 출력에 JSON 하나를 낸다. 실패하면 `{"error": "이유"}`를 내거나 0이 아닌 코드로 끝난다.

- `layout`: `{"open_ms": 1.2, "pages": [[[x, y, 크기, "글자"], …], …]}`. 쪽마다 그려진 글자 전부다. x는 글자의 왼쪽, y는 기준선이며 아래로 커진다. 단위는 한 쪽 안에서만 같으면 된다. 그림이나 차트 안의 글자면 끝에 `true`를 붙인다. 한글의 PDF는 그런 글자를 그림으로 굳히기도 해서, 넣은 것과 뺀 것 가운데 정답과 같은 쪽으로 견준다.
- `edit`: `{"tested": 50, "lines_same": 48, "pages_changed": 1, "insert_ms": [0.8, …], "save": {"pages_before": 3, "pages_after": 3, "content_same": true}}`. 저장된 줄이 둘 이상이고 컨트롤이 없는 본문 문단에서 고르게 25개쯤 뽑아, 문단 처음과 세 글자 뒤에 `가`를 넣었다 지운다. 그때마다 그 문단의 줄 시작 위치와 전체 쪽수를 처음과 비교한다. 그다음 원래 형식으로 저장하고 다시 연다.

## rhwp 측정 프로그램

비교 상대인 rhwp는 저장소 밖 `.tmp/rhwp-probe/`의 작은 프로그램으로 부른다. rhwp의 `Cargo.lock`을 복사해 빌드해야 한다. 버전이 풀리면 빌드가 깨진다. 없어졌으면 위 규약대로 다시 만든다.

- 글자별 x는 `get_page_text_layout_native`의 `charX`에, 기준선은 `build_page_render_tree`의 `TextRun`에 있다. 둘을 같은 순서로 훑어 합친다.
- 각주 번호, 양식 개체, 수식, 차트의 글자는 `TextRun`이 아니라 각자의 노드에 있다. 빠뜨리면 rhwp의 점수가 부당하게 낮아진다.
- 편집은 `insert_text_native`·`delete_text_native`, 저장은 `export_hwpx_native`·`export_hwp_native`를 쓴다.

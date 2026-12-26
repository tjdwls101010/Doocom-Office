# 구조

위층은 아래층만 쓴다. `cargo xtask layers`가 의존 방향과 입구 규칙을 검사한다.

| 층 | crate | 맡은 일 |
|---|---|---|
| L0 | `geom` | HWPUNIT 정수 단위, 사각형, 색, 그리기 기본 명령 |
| L1 | `model` | 문서 구조. 파일 형식·조판·화면을 모른다 |
| L1 | `fonts` | 글꼴 찾기·대체·폭, 셰이핑 |
| L1 | `equation` `metafile` `chart` | 수식·옛 그림·차트를 그리기 명령으로 |
| L1 | `ole` | OLE 저장소에서 차트 자료와 미리 그려 둔 모습 꺼내기 |
| L1 | `agents` | 사용자의 AI 명령줄 도구(Claude Code, Codex, Antigravity)를 띄우고 저마다 다른 말을 하나의 사건 흐름으로. 문서를 모른다 |
| L2 | `hwp5` `hwpx` | 형식마다 읽기와 쓰기를 한 crate에서. 형식의 이름은 밖으로 나가지 않는다 |
| L2 | `layout` | 줄·문단·표·개체·단·쪽 배치 → 표시 목록 |
| L3 | `paint` | 표시 목록 → CoreGraphics (macOS 전용) |
| L4 | `engine` | `Session`, 되돌리기, 명령 등록소, 파일 열기·저장 |
| L5 | `assist` | 두컴 AI의 부탁 하나의 처음과 끝: 문맥, 도구 셋, 모드, 멈춤, 소켓, `doocom mcp` |
| L6 | `ffi` | Swift가 부르는 C ABI |
| 앱 | `apps/cli`, `mac/` | 전달과 표시만 한다. 판단은 `engine`에 둔다 |

같은 층끼리는 서로 쓰지 않는다.

## 입구 규칙

- `lib.rs`는 하위 모듈을 비공개로 두고 입구만 `pub use`로 내보낸다. `pub mod`는 공용 어휘인 `geom`과 `model`에만 허용한다. `#[doc(hidden)]`으로 우회하지 않는다.
- 공개된 이름의 목록은 `crates/<이름>/api.txt`에 있다. 입구가 넓어지면 이 파일의 diff로 드러난다.
- 시험은 `crates/<이름>/tests/`에 둔다. `src/` 안에 `#[cfg(test)]`를 두지 않는다.
- Swift에서 C 함수를 부르는 곳은 `DoocomKit`뿐이다.

각 경계의 계약(무엇을 받아 무엇을 돌려주는가)은 계획의 「경계 계약」에 있다. 코드로 정해지면 그 crate의 문서 주석이 원본이다.

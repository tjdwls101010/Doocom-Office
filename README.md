<p align="center"><img src="docs/images/logo.svg" width="96" alt="두컴 로고. 붉은 잎 안에 흰 글자 ‘두’가 있다"></p>
<h1 align="center">Doocom Office</h1>
<p align="center"><strong>AI와 함께 쓰는 무료 한글 문서 편집기</strong></p>
<p align="center">hwp와 hwpx를 열고, 쓰던 Claude·GPT·Gemini에게 고쳐 달라고 말하고, 원래 형식 그대로 저장합니다.<br>Mac용 오픈소스이고, 한컴오피스가 없어도 됩니다. 한글과컴퓨터와는 관련이 없습니다.<br>앱은 무료입니다. AI는 Claude Code·Codex·Antigravity 가운데 하나를 설치하고 로그인해 두면 씁니다.</p>
<p align="center">
  <a href="https://github.com/tjdwls101010/Doocom-Office/releases/latest"><img src="https://img.shields.io/github/v/release/tjdwls101010/Doocom-Office?style=flat&label=%EC%B5%9C%EC%8B%A0%20%EB%B2%84%EC%A0%84&labelColor=555555&color=C4002F" alt="최신 버전"></a>
  <img src="https://img.shields.io/badge/macOS%2014%20%EC%9D%B4%EC%83%81-Apple%20Silicon-C4002F?style=flat&labelColor=555555" alt="macOS 14 이상, Apple Silicon">
  <img src="https://img.shields.io/badge/AI-Claude%20%C2%B7%20GPT%20%C2%B7%20Gemini-C4002F?style=flat&labelColor=555555" alt="Claude, GPT, Gemini와 함께 씁니다">
  <a href="#라이선스"><img src="https://img.shields.io/badge/%EB%9D%BC%EC%9D%B4%EC%84%A0%EC%8A%A4-MIT%20%2F%20Apache--2.0-C4002F?style=flat&labelColor=555555" alt="라이선스 MIT 또는 Apache-2.0"></a>
</p>
<p align="center"><a href="https://github.com/tjdwls101010/Doocom-Office/releases/latest"><strong>내려받기</strong></a> · <a href="#설치">처음 여는 법</a> · <a href="https://github.com/user-attachments/assets/e23e5321-eb9d-4269-b8f2-73875b860904">영상 크게 보기</a></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/demo.png">
    <img src="docs/images/demo.webp" alt="메모가 적힌 한글 파일을 두컴 AI의 입력칸에 붙이고 “이 메모로 보고서를 써 줘. 예산과 할 일은 표로.”라고 부탁하자, 빈 문서가 제목과 요약, 예산표, 담당자 표가 있는 한 쪽짜리 보고서가 된다. 더 짧게 다듬어 달라고 하자 고친 곳마다 번호가 붙고, 하나를 눌러 앞뒤 글을 본 뒤 모두 수락한다.">
  </picture>
</p>
<p align="center"><sub>실제 Doocom Office(두컴)의 화면을 엮었습니다(macOS 26의 리퀴드 모습). Claude가 보고서를 쓰는 데 걸린 약 45초는 짧게 줄였습니다.</sub></p>

## 말로 고칩니다

“이 메모로 보고서 써 줘”, “이 문단을 짧게 줄여 줘”, “날짜가 어긋난 곳을 찾아 줘”처럼 말하면 그 자리에서 고치고, 바뀐 줄을 종이 위에 색으로 보입니다. 거기에 마우스를 두면 이전 글이 바로 아래에 뜨고, 하나씩 수락하거나 되돌립니다. 고친 글은 바로 문서에 들어가므로, 확인하지 않고 저장하면 그대로 저장됩니다.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/review.png">
    <img src="docs/images/review.webp" alt="고친 곳 다섯의 목록에서 2번을 누르자 종이의 그 줄이 짚이고 앞뒤 글이 함께 보인다. 5번은 되돌리고, 나머지는 모두 수락한다.">
  </picture>
</p>

- **쓰던 구독을 그대로 씁니다.** Claude는 [Claude Code](https://claude.com/claude-code), GPT는 [Codex](https://github.com/openai/codex), Gemini는 [Antigravity](https://antigravity.google/download)를 통해 씁니다. 셋 가운데 하나를 이 Mac에 설치하고 로그인해 두세요. API 키는 필요 없고, 쓴 만큼은 그 계정에서 나갑니다.
- **처음에는 꺼져 있습니다.** 보기 메뉴의 ‘두컴 AI’나 설정에서 켭니다. AI 없이도 편집기의 모든 기능을 씁니다.
- **요청하면 문서의 글과 붙인 파일이 고른 AI의 회사로 갑니다.** 글을 조금만 골라도 문서 전체를 읽을 수 있습니다. 폴더를 붙이면 파일의 이름 목록과 AI가 골라 읽은 파일의 글만 갑니다. 어떻게 쓰이는지는 그 회사의 약관과 내 계정 설정을 따르며, Gemini는 끄지 않으면 서비스 개선에 쓰입니다. 자세한 것은 [두컴 AI 안내](docs/assistant.md)에 있습니다.

## 한글에서 보던 모습에 가깝게

| 쪽수 97.9% 일치 | 바이트 그대로 | hwp와 hwpx |
|:--|:--|:--|
| 한글이 만든 PDF가 있는 개발용 문서 1,782개 가운데 1,745개에서 **쪽수**가 한글과 같습니다. 한글이 파일에 저장한 줄 정보가 있을 때의 수치입니다. | 고치지 않은 부분은 원본의 바이트를 그대로 지킵니다. | 받은 형식 그대로 저장합니다. 두 형식 사이를 바꿀 수도 있고, 바꾸면서 잃는 것은 아는 대로 미리 알립니다. |

재는 법과 아직 다른 곳은 [docs/fidelity.md](docs/fidelity.md)에, 줄 정보가 없거나 글꼴이 없을 때는 [알아 둘 한계](docs/limits.md)에 있습니다.

## 이런 것도 됩니다

- **여러 문서**: 한 윈도우의 탭으로 열어 사이드바의 목록에서 오가고, 끌어서 따로 떼거나 합칩니다.
- **작업 기록과 비교**: 한 일을 하나씩 보고 원하는 시점으로 돌아갑니다. 이전 시점이나 다른 문서와 비교해 이전 글과 지금 글을 나란히 봅니다. 이전 시점과 비교할 때는 변경 하나만 되돌릴 수 있습니다.
- **템플릿**: 짧은 보고서, 추진 계획서, 업무보고, 공문, 회의록을 미리 보고 골라 시작합니다.
- **편집**: 표, 그림, 머리말과 꼬리말, 쪽 번호, 각주, 다단, 누름틀. 들쭉날쭉한 문단의 서식을 한 번에 맞춥니다.
- **⌘K**: 어느 메뉴에 있는지 몰라도 이름으로 모든 기능을 찾아 실행합니다.
- **내보내기**: PDF, PNG, 텍스트, Markdown, 인쇄.
- **암호 문서**를 열고 저장합니다. 배포용 문서는 읽기만 합니다.
- **Mac답게**: 저장하지 않은 내용의 복구, VoiceOver와 키보드만으로 쓰기, macOS 26에서는 바탕화면이 비치는 모습과 불투명한 모습.

전체 목록은 [할 수 있는 것](docs/features.md)에 있습니다.

## 설치

macOS 14 이상의 Apple Silicon Mac이 필요합니다. macOS 26에서 확인했고, 14와 15에서는 아직 확인하지 못했습니다.

1. [릴리스](https://github.com/tjdwls101010/Doocom-Office/releases/latest)에서 `Doocom-Office-….dmg`를 내려받아 열고, 앱을 Applications로 끌어다 놓습니다.
2. 처음 열면 macOS가 막습니다. Apple의 공증을 받지 않은 앱이기 때문입니다. 창을 닫고 **시스템 설정 › 개인정보 보호 및 보안**을 열어 화면을 **아래로 내린** 뒤 “그래도 열기”를 누르고, 다시 묻는 창에서도 “그래도 열기”를 고른 다음 Mac의 암호나 Touch ID로 확인하세요. 다음부터는 그냥 열립니다.
3. 문서를 두 번 눌러도 한컴 뷰어 같은 다른 앱으로 열리면, 첫 화면의 맨 아래나 **설정 › 일반**에서 **두컴으로 열기**를 누르세요. 이전 앱으로 되돌리는 단추도 거기에 있습니다. 그래도 다른 앱으로 열리는 파일이 있으면 Finder에서 그 파일을 고르고 **파일 › 정보 가져오기 › 다음으로 열기**에서 고른 뒤 **모두 변경**을 누르세요.

다음부터는 앱이 하루에 한 번 새 버전을 확인해 첫 화면과 상태줄에 알려 주고, 누르면 받아서 바꿉니다. 설정에서 끌 수 있습니다. 0.4.0까지에는 이 기능이 없어 한 번은 직접 받아야 합니다.

## 알아 둘 것

- **중요한 문서는 원본을 남겨 두고 쓰세요.** 저장한 문서가 한컴오피스 뷰어에서 열리는 것은 확인했지만, 한컴오피스 편집기에서 이어서 고치고 저장하는 것은 확인하지 못했습니다.
- **AI의 답과 고친 글은 틀릴 수 있습니다.** 확인하고 쓰세요.
- 수식, 차트, 메모는 보이고 보존되지만 아직 고치지 못합니다. HWP 3.x와 docx는 열지 못합니다.

그 밖의 것은 [알아 둘 한계](docs/limits.md)에 모았습니다.

## 터미널과 AI 에이전트

같은 엔진을 쓰는 명령줄 도구 `doocom`이 있어, 창 없이도 문서를 읽고 고칩니다. 터미널을 쓰는 AI에게 그대로 맡길 수 있습니다. 설치와 쓰는 법은 [docs/cli.md](docs/cli.md)에 있습니다.

```sh
doocom inspect 보고서.hwpx              # 문서의 요약
doocom convert 보고서.hwp 보고서.pdf
```

설정 › 두컴 AI에서 ‘터미널의 AI에 doocom 스킬 설치’를 켜 두면 Claude Code, Codex, Antigravity에서 “한글로 보고서 써 줘”만으로 됩니다. 앱 없이 `doocom`만 쓰면 Claude Code에 플러그인으로 설치합니다: `/plugin install doocom --marketplace tjdwls101010/Doocom-Office`

## 만드는 사람을 위한 안내

[rustup](https://rustup.rs)과 Xcode 명령줄 도구가 필요합니다. Rust 버전은 `rust-toolchain.toml`이 정합니다.

```sh
cargo xtask ci                                          # 형식, 린트, 시험, 층 검사
cargo xtask mac-test                                    # 앱의 화면 시험
cargo xtask bundle && open "dist/Doocom Office.app"
```

구조는 [docs/architecture.md](docs/architecture.md), 참여 방법은 [CONTRIBUTING.md](CONTRIBUTING.md)를 보세요.

## 감사의 말

먼저 길을 낸 오픈소스 프로젝트들에 감사드립니다. 코드를 가져다 쓰지는 않았지만, 이 프로젝트들이 없었다면 여기까지 오기 훨씬 어려웠을 것입니다.

- [rhwp](https://github.com/edwardkim/rhwp)(Edward Kim): Rust로 만든 한글 문서 뷰어이자 편집기. 조판을 채점한 문서와 PDF의 짝, 명세와 실제 파일이 다른 곳의 기록에서 많이 배웠습니다.
- [HOP](https://github.com/golbin/hop)(golbin): 한글 문서를 고치는 데스크톱 앱. 편집하는 느낌을 [나란히 견주며](docs/hop-comparison.md) 배웠습니다.
- [hwpx-owpml-model](https://github.com/hancom-io/hwpx-owpml-model)(한글과컴퓨터): 한컴이 공개한 HWPX의 요소와 속성 정의. HWPX를 읽고 쓰는 근거입니다.

## 라이선스

[MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 중 원하는 쪽을 고를 수 있습니다.

본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다. Doocom Office는 한글과컴퓨터와 관련이 없는 독립 오픈소스 프로젝트입니다. Claude, GPT, Gemini의 이름과 로고는 각 회사의 상표이고, 이 회사들은 Doocom Office와 관련이 없습니다([NOTICE](NOTICE)).

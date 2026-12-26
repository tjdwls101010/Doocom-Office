<img src="docs/images/logo.svg" width="88" alt="두컴 로고. 붉은 잎 안에 흰 글자 ‘두’가 있다">

# Doocom Office

Mac에서 한컴오피스 없이 한글 문서(`.hwp`, `.hwpx`)를 열고, 고치고, 저장해 돌려보내는 오픈소스 편집기입니다. 네이티브 macOS 앱과, 같은 엔진을 쓰는 명령줄 도구 `doocom`이 있습니다.

![표와 번호가 든 회의 결과 보고를 연 Doocom Office 창. 위에 리본, 왼쪽에 개요, 오른쪽에 글자 속성이 있다](docs/images/window.png)

## 할 수 있는 것

- **열기와 저장**: hwp와 hwpx를 열고 원래 형식으로 저장합니다. 고치지 않은 부분은 원본의 바이트 그대로 남습니다. 암호 문서를 열고 저장하며, 배포용 문서는 읽기만 합니다. 두 형식 사이를 바꿀 수 있고, 바꾸면서 잃는 것이 있으면 저장하기 전에 알립니다.
- **글자와 문단**: 언어별 글꼴, 장평, 자간, 문단 모양, 탭, 스타일, 글머리표, 문단 번호, 개요.
- **표**: 만들기, 줄과 칸 더하고 지우기, 합치기와 나누기, 크기 맞추기, 테두리와 배경, 쪽에서 나뉘는 방식, 표와 글 사이 바꾸기.
- **개체와 쪽**: 그림, 글상자, 기본 도형, 편집 용지, 구역, 다단, 머리말과 꼬리말, 쪽 번호, 각주와 미주. 바탕쪽은 문서에 있는 것을 고치고 감춥니다.
- **양식**: 누름틀을 만들고 채우기, 책갈피, 하이퍼링크.
- **내보내기**: PDF, PNG, 텍스트, Markdown, 인쇄.
- **⌘K**: 어느 메뉴에 있는지 몰라도 이름으로 모든 기능을 찾아 실행합니다.

수식, 차트, 메모, 글자 겹침, 덧말, 양식 개체는 보이고 저장할 때 보존되지만 아직 고칠 수는 없습니다. 변경 내용 추적이 든 hwp를 고쳐 저장하면 지운 글의 기록이 빠지며, 저장하기 전에 그렇다고 알립니다. HWP 3.x와 docx는 열지 못합니다.

## 설치

macOS 14 이상의 Apple Silicon Mac이 필요합니다.

1. [릴리스](https://github.com/tjdwls101010/Doocom-Office/releases)에서 `Doocom-Office-….dmg`를 내려받아 열고, 앱을 Applications로 끌어다 놓습니다.
2. 처음 열면 macOS가 막습니다. Apple의 공증을 받지 않은 앱이기 때문입니다. 창을 닫고 **시스템 설정 › 개인정보 보호 및 보안**을 열고 화면을 **아래로 내려** "그래도 열기"를 누르고, 다시 묻는 창에서도 "그래도 열기"를 고른 뒤 Mac의 암호나 Touch ID로 확인하세요. 다음부터는 그냥 열립니다.
3. 한컴 뷰어처럼 한글 문서를 여는 앱이 이미 있으면 두 번 눌러도 그 앱으로 열립니다. 바꾸려면 Finder에서 hwp 파일을 하나 고르고 **파일 › 정보 가져오기 › 다음으로 열기**에서 Doocom Office를 고른 뒤 **모두 변경**을 누르세요. hwpx 파일도 따로 한 번 더 합니다.

명령줄 도구만 쓰려면 `doocom-….tar.gz`를 내려받아 풀고 `doocom`을 `PATH`가 가리키는 곳에 두세요.

## 명령줄과 AI

`doocom`은 창 없이 문서를 읽고 고칩니다. 출력은 JSON이고, 명령의 목록과 인자는 도구가 스스로 설명하므로 터미널을 쓰는 AI에게 그대로 맡길 수 있습니다.

```sh
doocom inspect 보고서.hwpx              # 문서의 요약
doocom commands table.create            # 명령 하나의 인자와 예
doocom run 보고서.hwpx --script 고칠것.json --out 새보고서.hwpx
doocom convert 보고서.hwp 보고서.pdf
```

## 얼마나 같게 보이나

한글이 만든 PDF가 있는 개발용 문서 1,782개에서 쪽수가 같은 것은 1,745개(97.9%)입니다. 개발하는 동안 한 번도 들여다보지 않은 문서 100개에서는 100개 모두입니다. 재는 법과 아직 다른 곳은 [docs/fidelity.md](docs/fidelity.md)에 있습니다.

이 Mac에 없는 글꼴은 비슷한 글꼴로 그립니다. 글자의 모양은 다르지만 줄과 쪽은 원래 글꼴의 폭으로 나눕니다. 함초롬바탕 같은 원래 글꼴을 Mac에 설치하면 그 글꼴로 그립니다.

## 확인하지 못한 것

- 저장한 문서가 한컴오피스 뷰어에서 열리는 것은 확인했지만, **한컴오피스 편집기에서 이어서 고치고 저장하는 것은 확인하지 못했습니다.** 중요한 문서는 원본을 남겨 두고 쓰세요.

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

- [rhwp](https://github.com/edwardkim/rhwp)(Edward Kim): Rust로 만든 한글 문서 뷰어이자 편집기입니다. 공개된 문서와 한글이 만든 PDF의 짝으로 조판을 채점했고, 공식 명세와 실제 파일이 다른 곳을 정리한 기록에서 많이 배웠습니다. 조판이 얼마나 정확한지 견주는 기준이기도 했습니다.
- [HOP](https://github.com/golbin/hop)(golbin): 한글 문서를 고치는 데스크톱 앱입니다. 편집하는 느낌을 [나란히 견주며](docs/hop-comparison.md) 무엇을 갖춰야 하는지 배웠습니다.
- [hwpx-owpml-model](https://github.com/hancom-io/hwpx-owpml-model)(한글과컴퓨터): 한컴이 공개한 HWPX의 요소와 속성 정의입니다. HWPX를 읽고 쓰는 부분을 만들 때 가장 먼저 찾아본 근거입니다.

## 알림

본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.

Doocom Office는 한글과컴퓨터와 관련이 없는 독립 오픈소스 프로젝트입니다.

## 라이선스

[MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 중 원하는 쪽을 고를 수 있습니다.

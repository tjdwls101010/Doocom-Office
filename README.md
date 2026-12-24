# Doocom Office

Mac에서 한컴오피스 없이 한글 문서(`.hwp`, `.hwpx`)를 열고, 고치고, 저장해 돌려보내기 위한 오픈소스 편집기입니다. Rust 엔진 위에 네이티브 macOS 앱과 명령줄 도구 `doocom`을 만듭니다.

**아직 개발 중이라 쓸 수 있는 앱이 없습니다.** 지금 어디까지 왔는지는 [docs/STATUS.md](docs/STATUS.md)에 있습니다.

## 만드는 사람을 위한 안내

Apple Silicon Mac과 [rustup](https://rustup.rs)이 필요합니다. Rust 버전은 `rust-toolchain.toml`이 정합니다.

```sh
cargo xtask ci
```

구조는 [docs/architecture.md](docs/architecture.md), 참여 방법은 [CONTRIBUTING.md](CONTRIBUTING.md)를 보세요.

## 알림

본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.

Doocom Office는 한글과컴퓨터와 관련이 없는 독립 오픈소스 프로젝트입니다.

## 라이선스

[MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 중 원하는 쪽을 고를 수 있습니다.

# 참여하기

- 변경 전에 `docs/architecture.md`에서 crate 경계와 층 방향을 확인합니다.
- `cargo xtask ci`가 통과해야 합니다. `mac/`을 고쳤으면 macOS에서 `cargo xtask mac-test`도 통과해야 합니다. `ci`에는 들어 있지 않습니다.
- PR 하나에는 이유 하나만 담고, 제목은 `feat(layout): 어울림 그림 옆 줄 나눔`처럼 이유가 있는 crate를 적습니다.
- 다른 사람의 문서, 글꼴, 한컴 제품의 파일을 저장소에 넣지 않습니다. 시험 문서는 직접 만든 것만 `tests/fixtures/`에 출처와 함께 넣습니다.
- 다른 프로젝트의 코드를 옮기지 않습니다.

기여한 내용은 MIT OR Apache-2.0으로 배포됩니다.

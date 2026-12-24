# 지금 상태

- 계획: `.claude/plans/261224_두컴오피스 한글 편집기 신규 구축.md`
- 마일스톤: **M0 토대** 마무리 중
- 끝난 것: 저장소 골격, 층 검사(`xtask layers`), 채점기(`xtask corpus`)와 rhwp 기준 점수, 처음 보는 문서 100개
- 다음: M1 세로 한 줄기. `geom`·`model` → `hwpx` 읽기·쓰기 → 글자 조판 → `engine` → `doocom inspect`·`run` → 창
- 성진이 할 일: Command Line Tools 재설치(계획의 M0에 절차가 있다). `swift build`가 `PackageDescription` 링크 오류로, `swiftc`가 `redefinition of module 'SwiftBridging'`으로 실패한다. 그때까지는 계획에 적힌 `-vfsoverlay` 우회로 `swiftc`를 직접 부르면 된다(2026-12-24 확인).

## 최신 수치 (비교 상대 rhwp)

| 처음 보는 문서 | 저장 줄 그대로 | 저장 줄 지움 |
|---|---|---|
| 쪽수 일치 hwpx | 58/60 | 51/60 |
| 쪽수 일치 hwp | 40/40 | 37/40 |

자세한 것은 `docs/fidelity.md`에 있다.

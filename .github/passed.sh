#!/usr/bin/env bash
# 쓰는 법: passed.sh 작업 — 그 작업의 입력으로 열쇠를 만들고, 같은 열쇠로 시험이 끝까지 통과한 실행을 찾아 `$GITHUB_OUTPUT`에 name(기록의 이름), run(찾은 실행의 번호. 없으면 빈칸), engine(화면 시험이 쓸 엔진을 저장해 둘 이름)을 적는다.
#
# 기록은 시험이 통과한 뒤에만 올리는 아티팩트다. 실행 전체나 작업의 success는 시험이 돌았다는 뜻이 아니라서 보지 않는다. 캐시는 가지끼리 보이지 않아 쓰지 않는다.
# 포크에서 올린 기록은 믿지 않는다. 물을 수 없으면 없는 것으로 보고 시험을 돌린다.
set -euo pipefail
job=$1

# 무엇이 드는지가 아니라 무엇을 빼는지를 적는다. 그래야 새로 생긴 파일이 조용히 빠지지 않는다. 뺀 것을 시험이 읽게 되면 여기도 고친다.
case "$job" in
  linux) drop=() back=() ;;
  # 층 검사가 mac/의 Swift를 읽지만, 그것은 늘 모두를 보는 linux가 맡는다.
  mac-ci) drop=(':!mac' ':!docs' ':!.claude') back=(mac/Sources/CDoocom/include docs/validate.md) ;;
  mac-test-*) drop=(':!docs' ':!.claude/plans' ':(exclude,glob)*.md') back=() ;;
  *) echo "모르는 작업: $job" >&2; exit 2 ;;
esac
# 하나라도 실패하면 열쇠를 만들지 않도록 `&&`로 잇는다. `$( )` 안에서는 `set -e`가 듣지 않는다.
# 이름만 바뀐 것도 알도록 내용의 해시와 함께 모드와 경로를 넣는다.
inputs=$({
  git ls-files -s -z -- . ${drop[@]+"${drop[@]}"} && { [ ${#back[@]} = 0 ] || git ls-files --error-unmatch -s -z -- "${back[@]}"; }
} | git hash-object --stdin)

tools=$({
  uname -sm && rustc -vV &&
    if [ "$(uname)" = Darwin ]; then sw_vers && xcrun --show-sdk-version && xcrun clang --version && swift --version 2>/dev/null; else cat /etc/os-release; fi &&
    { env | grep -E '^(CARGO|RUST|CC|CFLAGS|MACOSX|SDKROOT|DEVELOPER_DIR)' | sort || true; }
} | tee /dev/stderr | git hash-object --stdin)

# 엔진을 만드는 것이 모두 똑같아야 저장해 둔 엔진을 쓴다. `hashFiles`는 이름만 바뀐 것을 몰라, 새로 만들면 실패할 소스에 옛 엔진을 이어 준다. xtask와 .github는 빌드하는 명령을 정하므로 든다.
engine=$(git ls-files --error-unmatch -s -z -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml .cargo brand.toml xtask/src/bundle.rs .github | git hash-object --stdin)

name="passed-$job-${inputs:?}-${tools:?}"
run=
# 사람이 다시 돌리라고 한 것도 앞 시도의 기록으로 건너뛰지 않는다.
if [ "${FULL:-}" = true ] || [ "${GITHUB_RUN_ATTEMPT:-1}" -gt 1 ]; then
  echo "새로 돌리라고 해서 기록을 찾지 않는다"
else
  trusted='[.artifacts[] | select((.expired | not) and .workflow_run.head_repository_id == (env.GITHUB_REPOSITORY_ID | tonumber)) | .workflow_run.id] | first // empty'
  run=$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=$name&per_page=100" --jq "$trusted") || run=
  [[ $run =~ ^[0-9]+$ ]] || run=
fi
echo "$name: ${run:-통과한 기록이 없다}"
if [ -n "$run" ]; then
  echo "**$job**: 실행 [$run]($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$run)에서 통과한 것과 같아 건너뜀" >> "$GITHUB_STEP_SUMMARY"
fi
{ echo "name=$name"; echo "run=$run"; echo "engine=engine-$engine-$tools"; } >> "$GITHUB_OUTPUT"

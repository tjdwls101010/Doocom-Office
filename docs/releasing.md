# 릴리스

앱은 하루에 한 번 `https://github.com/tjdwls101010/Doocom-Office/releases/latest/download/appcast.xml`을 읽어 새 버전을 압니다. **마지막 릴리스에 이 파일이 빠지면 아무도 새 버전을 알 수 없고, 업데이트 기능이 고장 난 버전을 내면 다음 버전을 앱으로 전할 길이 없습니다.** 그래서 게시하기 전에, 내보낼 파일 그대로 바뀌어 보는 것까지 합니다.

## 차례

1. `brand.toml`의 `version`을 올려 PR로 합칩니다. 합친 바로 그 커밋에서 GitHub의 검사를 **모두 새로** 돌립니다. 평소의 검사는 똑같은 입력으로 이미 통과한 것을 건너뛰고 저장해 둔 빌드를 꺼내 쓰는데, 내보낼 것은 그것에 기대지 않고 봅니다. 그사이 main에 다른 것을 올리지 않습니다. 통과하면 그 커밋에 `v<버전>` 태그를 답니다. 이 폴더에서 앱을 만든 적이 없으면 `cargo xtask bundle`을 먼저 한 번 돌립니다(서명하는 도구를 받습니다).

   ```sh
   gh workflow run ci --ref main -f full=true
   gh run list --workflow ci --event workflow_dispatch --json displayTitle,headSha,status,conclusion,url -q '.[] | select(.displayTitle == "모두 새로 돌림")' | head -1   # headSha가 내보낼 커밋이고 conclusion이 success인지
   ```

2. 바뀐 점을 마크다운으로 적습니다(`news.md`). 제목은 `## 새로 된 것`과 `## 고친 것`뿐입니다. 앱의 업데이트 창에 그대로 보입니다. 설치하는 법과 알려진 문제는 GitHub의 릴리스 글에만 적습니다.
3. `cargo xtask dmg --news news.md`를 돌립니다. `dist/`에 넷이 생깁니다: 앱의 dmg, CLI의 압축 파일, `SHA256SUMS.txt`, `appcast.xml`. 이 명령은 만든 dmg 안의 앱을 꺼내 그 앱의 공개 열쇠와 앱 ID로 두 서명을, `brand.toml`로 버전과 받는 주소를 확인합니다.
4. **이미 나간 앱이 받아들일지 봅니다.** 새 앱은 새 열쇠로 서명해도 통과하지만, 나간 앱은 제 안의 열쇠로만 믿습니다. 앞 버전의 dmg를 열어 둔 채로 돌립니다. 0.4.1은 업데이트가 든 첫 버전이라 견줄 앞 버전이 없습니다. `--by` 없이 돌립니다.

   ```sh
   cargo xtask check-feed dist/Doocom-Office-0.0.0-arm64.dmg dist/appcast.xml --by "/Volumes/Doocom Office/Doocom Office.app"
   ```

5. 만든 앱이 다음 버전으로 바뀌는지 봅니다. 아래 「가짜 서버로 보기」. 그 뒤 `(cd dist && shasum -a 256 -c SHA256SUMS.txt)`로 올릴 파일이 그대로인지 봅니다.
6. 초안을 만들어 **네 파일을 모두 올린 뒤에** 게시합니다. 게시한 뒤에 올리면 그사이 목록의 주소가 빕니다.

   ```sh
   gh release create v0.0.0 --draft --title "Doocom Office 0.0.0" --notes-file notes.md dist/Doocom-Office-0.0.0-arm64.dmg dist/doocom-0.0.0-arm64.tar.gz dist/SHA256SUMS.txt dist/appcast.xml
   gh release view v0.0.0 --json assets -q '.assets[].name'   # 넷인지 센다
   gh release edit v0.0.0 --draft=false --latest
   ```

7. 게시한 직후, 로그인하지 않은 채로 받아지는지와 앱이 믿을지 봅니다. 새 폴더에 받고, 하나라도 받지 못하면 멈춥니다. `brand.toml`의 버전이 아니면 확인도 실패합니다. 최신 주소는 게시하고 1~2분 동안 앞 버전의 목록을 주기도 하니(0.6.1), 앞 버전이라고 나오면 잠시 뒤에 다시 봅니다.

   ```sh
   D=$(mktemp -d) &&
   curl -fsSL https://github.com/tjdwls101010/Doocom-Office/releases/latest/download/appcast.xml -o "$D/appcast.xml" &&
   curl -fsSL "$(sed -n 's/.*enclosure url="\([^"]*\)".*/\1/p' "$D/appcast.xml")" -o "$D/doocom.dmg" &&
   cargo xtask check-feed "$D/doocom.dmg" "$D/appcast.xml"
   ```

8. 앞 버전의 앱에서 '업데이트 확인…'을 눌러 새 버전으로 바뀌는지 봅니다. 0.4.1 때는 앞 버전에 이 기능이 없으니, `brand.toml`의 버전만 낮춰 만든 앱으로 봅니다.

시험판은 `version`을 `0.5.0-rc1`처럼 적고 `--prerelease`로만 올립니다. `--latest`를 붙이지 않으면 앱은 시험판을 보지 못합니다. 시험판을 쓰던 사람은 같은 번호의 정식판으로 올라갑니다.

## 가짜 서버로 보기

내보낼 앱은 목록의 주소를 앱 설정 `updateFeed`로 바꿀 수 있습니다. 목록과 파일의 서명을 늘 확인하므로, 주소를 바꿔도 우리 열쇠로 서명하지 않은 것은 설치되지 않습니다.

1. 내보낼 dmg의 앱을 `/Applications`에 놓습니다.
2. `brand.toml`의 `version`을 더 높게, `repository`를 `http://127.0.0.1:8000`으로 잠깐 바꾸고 `cargo xtask dmg --news news.md --out dist/trial`로 하나 더 만듭니다. **`--out`을 빼면 올릴 파일을 덮습니다.** 끝나면 `git checkout brand.toml`로 되돌립니다.
3. `dist/trial`의 dmg를 새 폴더의 `releases/download/v<버전>/`에, 목록을 그 폴더에 두고 거기서 `python3 -m http.server 8000`으로 냅니다.
4. `defaults write io.github.tjdwls101010.doocom-office updateFeed http://127.0.0.1:8000/appcast.xml`을 적고 앱에서 업데이트합니다.
5. 끝나면 `defaults delete io.github.tjdwls101010.doocom-office updateFeed`로 되돌리고, 내보낼 앱을 다시 놓고, `dist/trial`을 지웁니다.

## 열쇠

새 버전은 우리 열쇠(EdDSA)로 서명합니다. Apple의 공증이 없으므로 가짜를 막는 벽은 이것 하나입니다.

- **비밀 열쇠**는 릴리스를 만드는 Mac의 키체인에 있습니다(서비스 `https://sparkle-project.org`, 계정 `doocom-office`). 사본은 성진의 Apple '암호' 앱에 있습니다. 채팅, 로그, 저장소, 남는 파일에 적지 않습니다.
- **공개 열쇠**는 `brand.toml`의 `update_key`이고 앱에 들어갑니다.
- 도구는 `cargo xtask bundle`을 한 번 돌리면 `mac/.build/artifacts/mac/Sparkle/bin/`에 있습니다. `generate_keys --account doocom-office -p`가 공개 열쇠를 보여 줍니다.
- **다른 Mac에서 릴리스하려면** 새로 만들지 말고 사본을 들여옵니다: 사본을 파일에 적어 `generate_keys --account doocom-office -f <파일>`로 넣고, `-p`가 `update_key`와 같은지 본 뒤 파일을 지웁니다.
- **열쇠를 바꾸려면** 옛 열쇠가 있어야 합니다. 옛 열쇠로 서명한 징검다리 버전에 새 공개 열쇠와 **새 목록 주소**를 함께 넣어 내고, 그 뒤로도 옛 주소에는 옛 열쇠로 서명한 목록(징검다리 버전을 가리키는 것)을 계속 둡니다. 한 주소의 목록을 새 열쇠로 바꿔 서명하면 징검다리를 건너뛴 앱은 영영 새 버전을 받지 못합니다. `cargo xtask dmg`는 서명하는 열쇠와 앱에 넣는 열쇠가 다르면 멈추고 목록의 주소도 `repository`에서 만들므로, 그때는 이 둘을 따로 받도록 먼저 고쳐야 합니다.
- 앱 ID를 바꿀 때도 같습니다. 옛 앱은 제 ID가 적힌 목록만 받아들이므로 목록에 옛 ID와 새 ID를 함께 적습니다.

## 고장 났을 때

| 무엇이 | 할 일 |
|---|---|
| 목록(appcast.xml)이 틀렸다 | 그 버전의 태그를 꺼내고, **게시한 dmg를 새 폴더에 받아** 그 목록만 다시 만든다: `cargo xtask feed <받은 dmg> --news news.md`. 옆에 생긴 `appcast.xml`을 같은 릴리스에 바꿔 올린다: `gh release upload v… <목록> --clobber`. `cargo xtask dmg`로 다시 만들면 dmg도 달라져, 게시한 dmg와 서명이 어긋나 아무도 업데이트하지 못한다. 다음에 확인하는 앱부터 바른 것을 본다 |
| 나간 버전에 결함이 있다 | 더 높은 버전을 낸다. 앱은 낮은 버전으로 내려가지 않는다 |
| 급히 새 버전을 막아야 한다 | 앞 릴리스를 `gh release edit v<앞> --latest`로 되돌린다. 아직 받지 않은 앱에서는 알림이 사라진다. 그 릴리스에 `appcast.xml`이 있어야 한다. 0.4.0과 그 앞에는 없어, 그리로 되돌리면 '업데이트 확인…'이 실패한다 |
| **업데이트 기능이 고장이다, 열쇠를 잃었다, 열쇠가 새어 나갔다** | 앱으로는 전할 수 없다. README의 맨 위와 새 릴리스 글에 직접 받아 바꾸는 방법을 적는다. 열쇠가 새어 나갔으면 GitHub 계정부터 지킨다: 가짜를 올릴 자리가 거기다 |

# 명령줄 도구 `doocom`

창 없이 문서를 읽고 고칩니다. 앱과 같은 엔진을 쓰고, 출력은 JSON이며, 명령의 목록과 인자는 도구가 스스로 설명하므로 터미널을 쓰는 AI에게 그대로 맡길 수 있습니다.

## 설치

[릴리스](https://github.com/tjdwls101010/Doocom-Office/releases/latest)에서 `doocom-….tar.gz`를 내려받아 풀고 `doocom`을 `PATH`가 가리키는 곳에 두세요.

## 쓰는 법

```sh
doocom inspect 보고서.hwpx              # 문서의 요약
doocom commands table.create            # 명령 하나의 인자와 예
doocom run 보고서.hwpx --script 고칠것.json --out 새보고서.hwpx
doocom convert 보고서.hwp 보고서.pdf
```

`doocom --help`와 `doocom <명령> --help`에 나머지가 있습니다.

## 열린 문서에 닿기

```sh
doocom inspect --open                   # 앱에 열어 둔 문서
```

`--open`은 앱의 설정에서 두컴 AI를 켜고 그 아래 '터미널에서 열린 문서 사용'도 켰을 때만 됩니다. **켜면 이 Mac의 다른 프로그램도 열린 문서를 읽고 고칠 수 있습니다.** 저장하지 않은 지금 내용을 읽고, 고친 것은 창에 바로 들어가 확인할 곳으로 표시됩니다.

## 터미널의 AI에 스킬 설치하기

Claude Code, Codex, Antigravity를 쓰면 스킬을 설치해 두는 편이 낫습니다. "한글로 보고서 써 줘", "이 양식 채워 줘"라고만 해도 `doocom`과 템플릿을 찾아 씁니다.

앱의 설정 › 두컴 AI에서 '터미널의 AI에 doocom 스킬 설치'를 켭니다. 두컴 AI를 켜지 않아도 됩니다. 이 Mac에 있는 도구의 스킬 폴더(`~/.claude/skills`, `~/.agents/skills`)에 앱 안의 스킬을 가리키는 링크를 두므로, 앱을 업데이트하면 스킬도 함께 바뀝니다. 그 자리에 다른 `doocom`이 있으면 건드리지 않습니다.

앱 없이 `doocom`만 쓰면 Claude Code에 플러그인으로 설치합니다.

```
/plugin install doocom --marketplace tjdwls101010/Doocom-Office
```

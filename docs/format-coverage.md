# 형식 대조표

공식 명세의 레코드·요소와 실제 문서에 나오는 것을 우리가 어떻게 다루는지 적는다. 고치지 않은 것은 언제나 원본 바이트로 남고, 새로 써야 하는데 옮기지 못하면 `SaveReport::lost`로 말한다. 여기서 "보존"은 뜻을 읽지 않고 원본대로 남긴다는 말이고, 다른 형식으로 바꿀 때는 잃었다고 말한다.

문서 수는 한글이 저장한 개발용 문서(rhwp가 저장한 것은 뺐다)에서 그것이 한 번이라도 나온 문서의 수다. hwp 641개, hwpx 832개다.

## hwp 레코드 (공식 명세 5.0의 태그 전부)

| 태그 | 이름 | 문서 수 | 다루는 법 |
|---|---|---|---|
| 16 | DOCUMENT_PROPERTIES | 641 | 구역 수는 읽고 고침. 시작 번호 여섯은 모델 `DocumentSetup::first_numbers`(아래 「문서 전체의 설정」). 커서 자리는 보존 |
| 17 | ID_MAPPINGS | 641 | 표마다의 수. 표가 바뀌면 고침 |
| 18 | BIN_DATA | 337 | 모델 `Document::resources` |
| 19 | FACE_NAME | 641 | 모델 `Styles::fonts`. 생김새 값(PANOSE)과 기본 글꼴은 보존 |
| 20 | BORDER_FILL | 640 | 모델 `Styles::border_fills` |
| 21 | CHAR_SHAPE | 641 | 모델 `Styles::char_shapes` |
| 22 | TAB_DEF | 641 | 모델 `Styles::tab_stops` |
| 23 | NUMBERING | 522 | 모델 `Styles::numberings` |
| 24 | BULLET | 78 | 모델 `Styles::bullets` |
| 25 | PARA_SHAPE | 641 | 모델 `Styles::para_shapes` |
| 26 | STYLE | 641 | 모델 `Styles::named` |
| 27 | DOC_DATA | 229 | 보존. 형식을 바꿀 때 말하지 않음 |
| 28 | DISTRIBUTE_DOC_DATA | 배포용만 | 푸는 데 씀 |
| 30 31 | COMPATIBLE_DOCUMENT, LAYOUT_COMPATIBILITY | 586 | 맞춘 프로그램은 모델 `DocumentSetup::compatibility`. 세부 항목(31)은 보존하고 0이 아니면 바꿀 때 말함. 줄 나눔(M3)에서 이 값에 따라 달라지는 것은 드러나지 않았음 |
| 32 | TRACKCHANGE | 456 | 보존. 새 파일에는 빈 것을 적고, 형식을 바꿀 때 말하지 않음 |
| 66 67 68 69 70 | 문단 머리·글·글자 모양·줄 배치·영역 | 641 | 모델 `Paragraph`, `StoredLayout` |
| 71 | CTRL_HEADER | 641 | 모델 `Control`(아래 표) |
| 72 | LIST_HEADER | 448 | 칸의 속성은 모델 `Cell`, 글은 `List` |
| 73 | PAGE_DEF | 641 | 모델 `PageSetup`, 제본과 용지 방향은 `SectionSetup` |
| 74 | FOOTNOTE_SHAPE | 641 | 모델 `NoteShape` |
| 75 | PAGE_BORDER_FILL | 641 | 모델 `PageBorders` |
| 76 | SHAPE_COMPONENT | 363 | 모델 `Shape`. 원래 크기, 행렬, 선, 채우기, 그림자 |
| 77 | TABLE | 406 | 모델 `Table` |
| 78 79 80 81 82 83 | 선·네모·타원·호·다각형·곡선 | 152까지 | 모델 `ShapeKind` |
| 84 | OLE | 92 | 모델 `Embedded`. 저장소 안의 차트는 그릴 때 `ole`이 꺼냄 |
| 85 | PICTURE | 248 | 모델 `Picture`. 네온·반사 같은 효과는 보존 |
| 86 | CONTAINER | 0 | 보존. 묶음은 SHAPE_COMPONENT로 읽음 |
| 87 | CTRL_DATA | 121 | 필드·책갈피·칸의 이름, 개체의 하이퍼링크, 라벨 용지, 프레젠테이션은 모델(아래 「덧붙은 자료」). 나머지는 보존 |
| 88 | EQEDIT | 50 | 모델 `Equation` |
| 90 | TEXTART | 0 | 보존 |
| 91 | FORM_OBJECT | 5 | 모델 `Form` |
| 92 | MEMO_SHAPE | 55 | 보존. 메모가 없는 문서의 메모 모양은 내용이 아니라서 바꿀 때 말하지 않음 |
| 93 | MEMO_LIST | 3 | 메모의 글은 그 메모를 단 필드의 `ListRole::Memo` |
| 94 | FORBIDDEN_CHAR | 614 | 모델 `DocumentSetup::forbidden`. 옮기기만 하고, 줄 나눔은 한글의 기본 목록을 씀 |
| 95 | CHART_DATA | 0 | 보존. 한글의 차트는 OLE에 있음 |
| 96 97 | TRACK_CHANGE, TRACK_CHANGE_AUTHOR | 5 | 모델 `TrackedChange`(변경마다 누가, 언제, 감춤). 문단 모양을 바꾼 기록은 보존 |
| 98 | VIDEO_DATA | 0 | 보존 |
| 115 | SHAPE_COMPONENT_UNKNOWN | 1 | 보존 |

## 컨트롤 (두 형식)

| hwp | hwpx | 문서 수 hwp / hwpx | 다루는 법 |
|---|---|---|---|
| secd | secPr | 641 / 815 | 용지, 개요 번호, 제본, 시작 번호, 첫 쪽 감추기, 격자, 주석 모양, 쪽 테두리, 바탕쪽의 글과 쓰이는 쪽은 모델 |
| cold | colPr | 639 / 815 | 모델 `Columns` |
| tbl | tbl | 406 / 522 | 틀, 칸의 글, 자리와 크기는 모델 |
| gso | pic, rect, ellipse, line, polygon, curve, container, ole, chart 등 | 363 / 445 | 글, 자리와 크기, 내용(`Shape`)은 모델. 글맵시와 동영상은 자리만 |
| eqed | equation | 50 / 39 | 캡션의 글, 자리와 크기, 스크립트는 모델 |
| head foot | header footer | 77, 42 / 39, 19 | 글과 어느 쪽에 쓰는지, 글의 세로 정렬은 모델 |
| fn en | footNote endNote | 58, 16 / 33, 15 | 글과 갈래는 모델. 번호의 글은 `atno`이고, 머리에 다시 적는 번호와 장식은 거기서 가져옴 |
| atno nwno | autoNum newNum | 110, 113 / 68, 61 | 모델 `AutoNumber`, `NewNumber` |
| pgnp pghd pgct | pageNum pageHiding | 156, 95, 4 / 116, 45 | 모델 `PageNumber`, `Hidden`, `PageParity`(pgct, `pageNumCtrl`) |
| %clk %hlk %fmu %bmk %xrf %usr %unk | fieldBegin fieldEnd | 46까지 / 129 | 모델 `Field`. 갈래와 이름과 명령 글을 갖고, 누름틀·하이퍼링크·메모의 값은 명령 글에서 푼다 |
| tcps tdut tcmt | compose, dutmal, hiddenComment, titleMark | 18 / 19 | 모델 `Overlap`, `Ruby`, `HiddenComment`, `TitleMark` |
| bokm idxm | bookmark indexmark | 16, 2 / 17, 2 | 모델 `Bookmark`, `IndexMark` |
| form | btn, checkBtn, edit 등 | 5 / 5 | 모델 `Form` |
| 영역 태그 | markpenBegin, insertBegin, deleteBegin, `t`의 charStyleIDRef | 36 / 7, 3 | 모델 `Highlight`, `Tracked`, `CharStyle`. 뜻을 모르는 태그는 처음과 끝의 짝만 |

## 파일의 다른 부분

| hwp 스트림 | hwpx 파트 | 다루는 법 |
|---|---|---|
| FileHeader | version.xml, mimetype | 보호 표시만 읽고, 암호를 걸거나 풀면 고침 |
| BodyText | Contents/section | 모델 |
| ViewText | 없음 | 배포용 문서의 본문. 읽기만 |
| BinData | BinData | 모델 `Document::resources` |
| 요약 정보 | content.hpf의 metadata | 모델 `Document::information`. 쪽수 같은 통계는 보존 |
| PrvText | Preview/PrvText.txt | 본문이 바뀌면 새로 적음 |
| PrvImage | Preview/PrvImage.png | 고치지 않으면 보존. 본문이나 모양이나 그림을 고쳐 저장하면 뺌(아래 「첫 쪽의 그림」) |
| 구역 정의 안, 구역 끝 | Contents/masterpage | 바탕쪽의 글과 쓰이는 쪽(`MasterPage`)은 모델. 두 구역이 한 파트를 함께 쓰는 hwpx(다른 프로그램이 만든 4개)는 앞 구역의 것으로만 읽고, 다른 형식으로 바꾸면 잃었다고 말함 |
| DocOptions, Scripts, DocHistory | settings.xml, Scripts, META-INF/container.rdf | 보존. 새 hwp에는 빈 스크립트와 빈 `_LinkDoc`을 적고, hwpx의 구역이 늘거나 줄면 `container.rdf`를 새로 적음 |

## hwpx 모양 표

`fontfaces`, `borderFills`, `charProperties`, `tabProperties`, `numberings`, `bullets`, `paraProperties`, `styles`는 모델이다. `trackChanges`(3)는 기록을 단 표시마다 모델에 있다. `memoProperties`(125), `docOption`, `trackchageConfig`, `metaTag`(73)는 보존하고, 형식을 바꿀 때 말하지 않는다.

## 문서 전체의 설정

모델 `Document::setup`(`DocumentSetup`)에 담아 두 형식 사이에서 옮긴다. 원본이 있는 문서에는 원본대로 남고, 값을 바꾸는 명령은 없다.

| 무엇 | hwp | hwpx | 대응의 근거 |
|---|---|---|---|
| 시작 번호(쪽, 각주, 미주, 그림, 표, 수식) | DOCUMENT_PROPERTIES의 2바이트째부터 | `beginNum` | 명세 표 14의 이름과 차례. 0은 정하지 않은 것이라 1로 읽는다: 0이 적힌 hwp의 짝(`stroke`, `patterns`, `pdf-import-nested-table` 등 5개)에는 1이 적혀 있다. 1이 아닌 값이 두 형식에 함께 있는 짝은 없다 |
| 맞춘 프로그램 | COMPATIBLE_DOCUMENT의 0, 1, 2 | `targetProgram`의 `HWP201X`, `HWP200X`, `MS_WORD` | 명세 표 55와 한컴이 공개한 OWPML 모델의 번호가 같다. 값이 적힌 짝 219개는 모두 0과 `HWP201X`다. 다른 값(`Hunmin` 등)은 바꿀 때 말한다 |
| 금칙 글자 | FORBIDDEN_CHAR. 목록 넷의 글자 수(4바이트씩) 뒤에 글자들 | `forbiddenWordList`. UTF-16 글의 base64 넷이고 빈 목록은 빈칸 하나 | 목록이 있는 짝 셋이 글자까지 같다(그 하나는 다른 목록이다). 목록이 모두 빈 hwp의 짝에는 요소가 없다 |
| 레이아웃 호환성의 세부 항목 | LAYOUT_COMPATIBILITY의 비트 | `layoutCompatibility`의 자식 요소 | 대응을 모른다. 0이 아니거나 비어 있지 않으면 잃었다고 말한다 |

화면의 번호도 시작 번호를 따른다(`layout-rules.md`의 「문서의 시작 번호」).

## 첫 쪽의 그림

문서를 고쳐 저장하면 미리보기 그림을 뺀다. 형식 crate(L2)는 쪽을 그리는 `paint`(L3, macOS 전용)를 부를 수 없어 새로 그려 넣지 못하고, 옛것을 두면 지운 내용이 그림으로 남는다. hwp에서는 스트림을 지우기 전에 0으로 덮는다. 섹터가 비었다고만 적으면 내용이 파일에 남기 때문이다. 문서 정보만 고친 저장에는 남는다.

그림이 없어도 한글은 문서를 연다. 한글이 PDF로 인쇄한 개발용 문서 가운데 hwp 819개 중 20개, hwpx 967개 중 355개에 그림이 없다. hwpx의 다른 파트가 이 그림을 가리키는 문서도 없다(1,285개). Finder의 축소판과 훑어보기는 우리가 쪽을 그려 보인다.

## 쓰기

위에서 모델이라 적은 것은 두 형식 모두 원본 없이도 모델만으로 쓴다. 원본이 있으면 바뀐 값만 원본에 고쳐 넣고, 모르는 비트와 바이트와 글자는 원본대로 남긴다. 쓴 것은 그 자리에서 다시 읽어 모델과 견주고, 형식에 자리가 없는 값은 `SaveReport::lost`로 말한다. 구역은 더하고 지우고 옮기고 복사할 수 있고, 새 그림·OLE 개체·차트는 파일에 담는다. hwp에는 차트의 자리가 저장소 안에만 있어서, 따로 둔 차트의 자료를 OLE 저장소의 `OOXMLChartContents`로 넣는다.

`cargo xtask roundtrip`이 개발용 문서마다 두 형식에서 같은 것을 본다: 원본의 이름표를 떼고 모델만으로 써도, 다른 형식으로 바꿔도 표·개체·설정·모양 표·문서 정보가 같은가, 값 하나를 바꾸면 그 값이 적힌 레코드나 태그만 달라지는가. 다르면 저장이 그 자리에서 그것을 잃었다고 말했어야 하고, 말하지 않았으면 문제로 센다.

### 원본이 없으면 잃는 것

원본 없이 쓰거나 형식을 바꾸면 다음을 잃었다고 말한다.

| 무엇 | hwp에서 온 것 | hwpx에서 온 것 |
|---|---|---|
| 모델에 뜻이 없는 컨트롤 | 뜻을 모르는 영역 태그, 짝을 잃은 표시, 옛 문서의 알 수 없는 컨트롤 | 짝을 잃은 표시 |
| 내용을 모르는 개체 | 글맵시, 동영상 | 글맵시, 동영상 |
| 개체 | 그림의 효과, 뜻을 모르는 매개변수 | 그림의 효과, 뜻을 모르는 매개변수와 메타태그 |
| 칸과 글상자 | 글상자의 이름 | 글상자의 필드 이름, 칸의 메타태그 |
| 구역 | 첫 문단이 아닌 곳에 든 구역 정의 | 첫 문단이 아닌 곳에 든 구역 정의, 메모가 있는 구역의 메모 모양, 원고지, 줄 번호, 다른 구역과 함께 쓰는 바탕쪽 |
| 글 목록 | 캡션·머리말·주석·바탕쪽 글의 방향과 줄바꿈과 세로 정렬(머리말, 꼬리말, 캡션의 세로 정렬은 모델에 있다) | 왼쪽과 같음 |
| 아무도 가리키지 않는 그림 | 그림의 수 | 그림의 수 |
| 문서 전체의 설정 | 레이아웃 호환성, 모르는 프로그램에 맞춘 호환 문서, 읽지 못한 금칙 글자 | 왼쪽과 같음 |
| 글자 | U+FFFC, U+FFFE, U+FFFF, 짝 없는 서로게이트, 예약된 제어 문자 | 글에 담을 수 없는 글자 |
| 파일의 다른 부분 | 스크립트, 문서 이력, `_LinkDoc` 등 스트림의 이름 | 스크립트 등 파트의 이름 |

각주, 미주, 바탕쪽의 글에서 방향과 줄바꿈과 세로 정렬이 기본값이 아닌 문서는 없다(hwp의 주석 2,761개와 바탕쪽 222개, hwpx의 주석 1,333개와 바탕쪽 150개). hwp의 목록 머리에도 칸과 같은 자리가 있지만 거기서도 같은 뜻인지 볼 수 없어, 옮기지 않고 말한다.

받는 형식에 자리가 없는 값도 말한다.

- **hwp**: 본문의 앞에 놓는 바탕쪽(자리를 모른다), 그림과 OLE의 테두리가 놓이는 쪽, 2바이트를 넘는 여백, 단에 맞춘 세로 자리, 너비와 높이를 모두 종이의 비율로 정한 글자처럼 취급하는 개체, 256번째부터의 스타일을 쓰는 문단(한 바이트 번호로 가리킨다), 입체 취소선(그 번호가 긋지 않았다는 뜻이다), 묶음 자체의 선.
- **hwpx**: 직접 정한 구역의 시작 쪽 번호. `pageStartsOn`의 알려진 세 값에서는 한글이 적힌 번호를 쓰지 않아 적을 방법을 모른다. 그림의 무늬 효과와 입체 취소선과 묶음 자체의 선도 적을 이름이나 자리가 없다.

뜻을 몰라 말없이 기본값이 되는 비트가 hwp에 있다: 표 속성의 25·26번, 칸 속성의 8·10번, 개체 속성의 28·31번, 요소 속성의 16·17·26·29번 비트. 한글 문서마다 값이 다르고 HWPX에는 짝이 되는 속성이 없다.

### 꺼진 것에 남은 값

두 형식 모두 꺼진 것의 나머지 값을 남겨 둔다. 읽을 때는 뜻이 없어 모델에 담지 않으므로, 켤 때 그대로 두면 사용자가 정하지 않은 값이 되살아난다. 그래서 켜는 순간에만 새 값으로 덮고, 덮은 것은 잃은 것으로 세지 않는다.

| 꺼진 것 | hwp | hwpx |
|---|---|---|
| 도형과 그림과 주석의 선 | 종류 0. 굵기, 색, 화살표가 남는다 | `style`이나 `type`이 `NONE` |
| 화살표 | 갈래 0. 크기와 채움이 남는다 | `headStyle`·`tailStyle`이 `NORMAL` |
| 직접 정한 시작 쪽 번호 | 갈래(20~21번 비트)와 번호 가운데 하나만 남는다 | 없음 |
| 글자처럼 취급한 개체의 크기 기준 | 너비와 높이의 기준이 모두 0 | `widthRelTo`와 `heightRelTo`가 모두 `PAPER`. 떼어 놓을 때 길이라고 고쳐 적는다 |
| 누름틀의 이름 | `CTRL_DATA`에 빈 이름 | `name=""` |

목차나 모양 표에 없는 것을 가리키는 파일도 있다. 새 그림에는 문서가 이미 가리키는 이름이나 꾸러미에 이미 있는 파일의 이름을 주지 않고, hwpx 모양 표의 번호를 건너뛴 자리를 쓰게 되면 그 항목을 번호의 차례에 맞는 자리에 더한다. 번호와 글머리표와 글꼴의 표도 같다.

### 필드와 표시의 두 형식

`cargo xtask roundtrip`이 필드와 표시를 다른 형식으로 바꿔 견주고, 구간은 덮는 글로 견준다.

| 무엇 | hwp | hwpx |
|---|---|---|
| 필드의 갈래 | 네 글자 이름(`%clk`). 메모와 교정 부호는 컨트롤 머리에 `%unk`이고 글 속의 8단위에 제 이름이 있다 | `type`과, 그 네 글자를 수로 적은 `fieldid` |
| 고친 적이 있는가 | 속성의 15번 비트 | `dirty` |
| 양식 모드에서 고칠 수 있는가 | 속성의 0번 비트 | `editable` |
| 하이퍼링크의 보기 상태(눌러 본 색) | 속성의 11~14번 비트. 문서의 내용이 아니라 옮기지 않는다 | 없음 |
| 기타 속성(명세에 뜻이 없다) | 누름틀 9, 계산식과 사용자 정보 8, 책갈피 2, 나머지 0 | 매개변수 `Prop`. 같은 수다 |
| 메모와 교정 부호의 번호 | 필드의 마지막 4바이트 | `zorder`. 없으면 -1 |
| 메모의 글 | 마지막 구역의 끝(`MEMO_LIST`, 번호로 잇는다) | 필드 안의 `subList` |
| 메모를 단 때 | 명령 글 속의 FILETIME(세계시) | 매개변수 `CreateDateTime`. 한국 시각에 `Z`를 붙인다(`aift.hwpx`) |
| 영역 태그의 위 8비트 | 0 글자 스타일이 있는 문단의 글 전체(뜻이 없다, 427개 가운데 422개), 1 글자 스타일, 2 형광펜, 0x10 넣음, 0x11 지움, 0x12 글자 모양, 0x13 문단 모양. 뒤의 넷은 아래 24비트가 1부터 센 기록의 번호 | `charStyleIDRef`, `markpenBegin`, `insertBegin`·`deleteBegin`의 `TcId`, `run`의 `charTcId`, `p`의 `paraTcId` |
| 변경의 기록 | 96: 갈래, 연·월·일·시·분, 만든 이의 번호, 덧붙은 길이, 감춤. 97: 이름, 1, 색 | `trackChange`, `trackChangeAuthor` |
| 앞 문단에 이어진 문단 | 문단 머리의 22바이트째 | `merged` |
| 제목 차례에 넣기와 빼기 | 글 속의 코드 8 `titM`, `ngiM` | `titleMark`의 `ignore`가 1과 0 |
| 크기 고정, 개체 보호 | 개체 속성의 20번과 30번 비트. 30번은 `lock`과 2,122개가 모두 같다(켜진 것은 하나) | `sz`의 `protect`, `lock` |

두 필드가 서로 엇갈려 끝나는 문단(`mois-presidential-archive-mou-2026.hwpx`)은 hwp에서 안쪽부터 끝나는 것으로 읽힌다. hwp의 끝 표시에는 어느 시작의 것인지가 없다. 두 끝이 붙어 있어 덮는 글은 같다. 문단에 걸친 변경 추적은 hwp에서 문단마다 나뉘고, 사이의 문단 끝도 덮는 것으로 적힌다.

**덧붙은 자료(`CTRL_DATA`)**: 묶음 0x21B의 0x4000이 필드와 책갈피의 이름이고, 0x26F 안의 0x265가 개체의 하이퍼링크다. 표의 0x242는 라벨 용지, 구역 정의의 0x219는 프레젠테이션이다. 칸의 이름은 레코드가 아니라 목록 머리의 38바이트째 `0xFF` 뒤에 같은 묶음으로 있다(4,935칸).

**미해결**: `143E433F503322BD33.hwp`의 개체에 붙은 0x3003 묶음 안의 0x7001은 뜻을 모른다.

### 한글이 hwpx에 적는 꼴

한글이 쓴 개발용 hwpx 489개에서 셌다. 새로 적는 것은 이 꼴을 따른다.

| 꼴 | 확인한 수 |
|---|---|
| 개체의 지금 크기(`curSz`)는 만들 때의 크기와 같은 쪽을 0으로 적는다 | 같은 값을 적은 것 2, 0으로 적은 것 6,114 |
| 묶음 안에서의 자리(`offset`)는 옮기기 행렬의 값과 같다 | 6,302개 모두 |
| 묶음 안의 개체는 크기·자리·여백이 없고 `zOrder`가 0, `numberingType`이 `NONE`이다 | 2,922개 모두 |
| 머리말과 꼬리말의 글 너비는 본문의 너비이고 높이는 용지의 머리말·꼬리말 여백이다 | 76개 모두 |
| 바탕쪽의 글 크기는 용지에서 네 여백과 제본, 머리말과 꼬리말 여백을 뺀 것이다 | 68개 모두 |
| 음수를 부호 없는 32비트 수로 적는 자리: 개체의 자리, 묶음 안의 자리, 칸의 여백, 선의 굵기, 지금 크기 | 자리는 부호를 그대로 적은 것도 48 |
| 수식의 글에 앞이나 뒤의 빈칸이 있으면 `xml:space="preserve"`를 적는다 | 1,064개 모두이고, 적지 않은 것에는 앞뒤 빈칸이 없다 |
| `run`이 개체로 끝나면 빈 `<hp:t/>`가 뒤따른다 | 표 3,865 / 없는 것 287 |
| 주석의 `number`와 장식 글자는 그 글 속의 번호와 같다 | 1,232개 가운데 1,224개 |
| 돌린 개체의 `rotateimage`는 HWP 속성의 19번 비트와 같다. 돌리지 않은 개체의 값은 짝에서도 다르고 뜻이 없다 | 네 문서의 짝에서 29개 모두 |
| 돌린 그림의 `rotateimage`는 1이다 | hwpx 8개와 hwp 30개 모두 |

**미해결**: 주석의 `flag`(32개)와 타원의 `start2`·`end2`는 뜻을 모른다. 새로 적을 때 앞의 것은 빼고 뒤의 것은 `start1`·`end1`과 같게 둔다. 너비가 서로 다른 단(`colSz`)을 한글이 적은 문서는 없어서 구분선(`colLine`) 뒤에 두었다. 한글은 hwp의 차트를 hwpx로 저장할 때 OLE 저장소의 자료를 `Chart/` 파트로 꺼내지만 우리는 OLE 개체로만 옮긴다.

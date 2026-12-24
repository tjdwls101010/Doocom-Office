# 형식 대조표

공식 명세의 레코드·요소와 실제 문서에 나오는 것을 우리가 어떻게 다루는지 적는다. 고치지 않은 것은 언제나 원본 바이트로 남고, 새로 써야 하는데 옮기지 못하면 `SaveReport::lost`로 말한다. 여기서 "보존"은 뜻을 읽지 않고 원본대로 남긴다는 말이고, 다른 형식으로 바꿀 때는 잃었다고 말한다.

문서 수는 한글이 저장한 개발용 문서(rhwp가 저장한 것은 뺐다)에서 그것이 한 번이라도 나온 문서의 수다. hwp 641개, hwpx 832개다.

## hwp 레코드 (공식 명세 5.0의 태그 전부)

| 태그 | 이름 | 문서 수 | 다루는 법 |
|---|---|---|---|
| 16 | DOCUMENT_PROPERTIES | 641 | 구역 수만 읽음. 시작 번호와 커서 자리는 보존 |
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
| 27 | DOC_DATA | 229 | 보존 |
| 28 | DISTRIBUTE_DOC_DATA | 배포용만 | 푸는 데 씀 |
| 30 31 | COMPATIBLE_DOCUMENT, LAYOUT_COMPATIBILITY | 586 | 보존. 줄 나눔(M3)에서 이 값에 따라 달라지는 것은 드러나지 않았음 |
| 32 | TRACKCHANGE | 456 | 보존 |
| 66 67 68 69 70 | 문단 머리·글·글자 모양·줄 배치·영역 | 641 | 모델 `Paragraph`, `StoredLayout` |
| 71 | CTRL_HEADER | 641 | 종류와 안의 글을 모델 `Control`로. 나머지는 보존(아래 표) |
| 72 | LIST_HEADER | 448 | 칸의 속성은 모델 `Cell`, 글은 `List` |
| 73 | PAGE_DEF | 641 | 모델 `PageSetup`, 제본과 용지 방향은 `SectionSetup` |
| 74 | FOOTNOTE_SHAPE | 641 | 모델 `NoteShape` |
| 75 | PAGE_BORDER_FILL | 641 | 모델 `PageBorders` |
| 76 | SHAPE_COMPONENT | 363 | 모델 `Shape`. 원래 크기, 행렬, 선, 채우기, 그림자 |
| 77 | TABLE | 406 | 모델 `Table` |
| 78 79 80 81 82 83 | 선·네모·타원·호·다각형·곡선 | 152까지 | 모델 `ShapeKind` |
| 84 | OLE | 92 | 모델 `Embedded`. 저장소 안의 차트는 아직 꺼내지 않음 |
| 85 | PICTURE | 248 | 모델 `Picture`. 네온·반사 같은 효과는 보존 |
| 86 | CONTAINER | 0 | 보존. 묶음은 SHAPE_COMPONENT로 읽음 |
| 87 | CTRL_DATA | 121 | 보존. 누름틀의 이름 등(M5) |
| 88 | EQEDIT | 50 | 모델 `Equation` |
| 90 | TEXTART | 0 | 보존 |
| 91 | FORM_OBJECT | 5 | 보존 |
| 92 | MEMO_SHAPE | 55 | 보존 |
| 93 | MEMO_LIST | 3 | 보존. 메모의 글(25개)은 `inspect`에 보이지 않음 |
| 94 | FORBIDDEN_CHAR | 614 | 보존. 금칙은 한글의 기본 목록을 씀. 문서에 든 목록은 아직 읽지 않음 |
| 95 | CHART_DATA | 0 | 보존. 한글의 차트는 OLE에 있음 |
| 96 97 | TRACK_CHANGE, TRACK_CHANGE_AUTHOR | 5 | 보존 |
| 98 | VIDEO_DATA | 0 | 보존 |
| 115 | SHAPE_COMPONENT_UNKNOWN | 1 | 보존 |

## 컨트롤 (두 형식)

| hwp | hwpx | 문서 수 hwp / hwpx | 다루는 법 |
|---|---|---|---|
| secd | secPr | 641 / 815 | 용지, 개요 번호, 제본, 시작 번호, 첫 쪽 감추기, 격자, 주석 모양, 쪽 테두리, 바탕쪽의 글은 모델 |
| cold | colPr | 639 / 815 | 모델 `Columns` |
| tbl | tbl | 406 / 522 | 틀, 칸의 글, 자리와 크기는 모델 |
| gso | pic, rect, ellipse, line, polygon, curve, container, ole, chart 등 | 363 / 445 | 글, 자리와 크기, 내용(`Shape`)은 모델. 글맵시와 동영상은 자리만 |
| eqed | equation | 50 / 39 | 캡션의 글, 자리와 크기, 스크립트는 모델 |
| head foot | header footer | 77, 42 / 39, 19 | 글과 어느 쪽에 쓰는지는 모델 |
| fn en | footNote endNote | 58, 16 / 33, 15 | 글과 갈래는 모델. 번호의 글은 `atno` |
| atno nwno | autoNum newNum | 110, 113 / 68, 61 | 모델 `AutoNumber`, `NewNumber` |
| pgnp pghd pgct | pageNum pageHiding | 156, 95, 4 / 116, 45 | 모델 `PageNumber`, `Hidden`. 홀짝 조정(pgct)은 자리만 |
| %clk %hlk %fmu %bmk %xrf %usr %unk | fieldBegin fieldEnd | 46까지 / 129 | 처음과 끝의 짝을 모델. 종류와 명령은 보존(M5) |
| tcps tcmt | compose, dutmal, titleMark 등 | 18 / 19 | 자리만 모델 |
| bokm idxm | bookmark indexmark | 16, 2 / 17, 2 | 자리만 모델 |
| form | btn, checkBtn, edit 등 | 5 / 5 | 자리만 모델 |
| 영역 태그 | markpenBegin, insertBegin, deleteBegin 등 | 36 / 7, 3 | 처음과 끝의 짝을 모델 |

## 파일의 다른 부분

| hwp 스트림 | hwpx 파트 | 다루는 법 |
|---|---|---|
| FileHeader | version.xml, mimetype | 보호 표시만 읽고, 암호를 걸거나 풀면 고침 |
| BodyText | Contents/section | 모델 |
| ViewText | 없음 | 배포용 문서의 본문. 읽기만 |
| BinData | BinData | 모델 `Document::resources` |
| 요약 정보 | content.hpf의 metadata | 모델 `Document::information`. 쪽수 같은 통계는 보존 |
| PrvText | Preview/PrvText.txt | 본문이 바뀌면 새로 적음 |
| PrvImage | Preview/PrvImage.png | 보존. **본문을 고쳐도 옛 첫 쪽이 남는다.** 쪽을 그리게 되면(M4) 새로 적음 |
| 구역 정의 안, 구역 끝 | Contents/masterpage | 바탕쪽의 글은 모델 |
| DocOptions, Scripts, DocHistory | settings.xml, Scripts, META-INF/container.rdf | 보존 |

## hwpx 모양 표

`fontfaces`, `borderFills`, `charProperties`, `tabProperties`, `numberings`, `bullets`, `paraProperties`, `styles`는 모델이다. `memoProperties`(125), `forbiddenWordList`(77), `trackChanges`(3), `compatibleDocument`, `docOption`, `trackchageConfig`, `beginNum`, `metaTag`(73)는 보존한다.

모델이 읽는 자리·단·번호·구역 설정과 개체의 내용은 아직 **쓰지 못한다**. 고치지 않으면 원본 바이트로 남고, 바꾼 채 저장하면 잃는다고 보고한다. 형식을 바꾸는 저장도 이것들을 옮기지 못하고 같은 보고를 한다.

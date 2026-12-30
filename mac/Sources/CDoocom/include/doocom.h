// crates/ffi에서 `cargo xtask gen`이 만든다. 손으로 고치지 않는다.

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * 결과를 넣으려 한 것이 어떻게 됐는가
 */
typedef enum DoocomTaken {
  DoocomTaken_Taken,
  /**
   * 글자를 조합하거나 모양을 입혀 보는 중이다. 결과는 그대로 있다. 조금 뒤에 다시 부른다.
   */
  DoocomTaken_Busy,
  /**
   * 맞춘 뒤에 문서가 또 바뀌었다. `doocom_room_fit`부터 다시 한다.
   */
  DoocomTaken_Stale,
  /**
   * 넣을 결과가 없다.
   */
  DoocomTaken_Nothing,
} DoocomTaken;

/**
 * 커서를 움직이는 방법
 */
typedef enum DoocomMotion {
  DoocomMotion_Left,
  DoocomMotion_Right,
  DoocomMotion_Up,
  DoocomMotion_Down,
  DoocomMotion_LineStart,
  DoocomMotion_LineEnd,
  DoocomMotion_DocumentStart,
  DoocomMotion_DocumentEnd,
} DoocomMotion;

/**
 * 저장이 어떻게 끝났는가
 */
typedef enum DoocomSaved {
  DoocomSaved_Saved,
  /**
   * 저장됐지만 그 순간 다른 프로그램도 저장했다. 그 내용이 남은 곳은 `reason`에 있다.
   */
  DoocomSaved_SavedWithConflict,
  /**
   * 잃는 것이 있어 저장하지 않았다. `reason`은 잃는 것의 목록으로, 한 줄에 하나다. 사용자가 허락하면 `allow_loss`로 다시 부른다.
   */
  DoocomSaved_WouldLose,
  /**
   * 연 뒤에 다른 프로그램이 그 파일을 바꿔 저장하지 않았다. 다른 이름으로는 저장할 수 있다.
   */
  DoocomSaved_ChangedOutside,
  /**
   * 그 자리에 쓸 수 없다(읽기 전용 파일, 권한, 읽기 전용 디스크). 다른 곳에는 저장할 수 있다.
   */
  DoocomSaved_NotWritable,
  DoocomSaved_Failed,
} DoocomSaved;

/**
 * 문서에 든 그림들. 떼어 낸 뒤에 문서를 고치거나 세션을 닫아도 그대로다. 한 번에 한 스레드만 쓴다. `doocom_album_free`로 돌려준다.
 */
typedef struct DoocomAlbum DoocomAlbum;

/**
 * 부탁에 붙인 자료 하나. 같은 것을 여러 부탁에 붙일 수 있다.
 */
typedef struct DoocomAttachment DoocomAttachment;

typedef struct DoocomDesk DoocomDesk;

/**
 * 터미널의 `doocom … --open`이 두드리는 문. 사람이 설정에서 켰을 때만 연다.
 */
typedef struct DoocomDoor DoocomDoor;

/**
 * 부탁에 붙인 폴더 하나
 */
typedef struct DoocomFolder DoocomFolder;

/**
 * 인쇄할 쪽들. PDF로 내보낸 것과 같은 쪽이고, 채우지 않은 누름틀의 안내문처럼 화면에만 보이는 것이 없다. 떼어 낸 뒤에 문서를 고치거나 세션을 닫아도 그대로다. 한 번에 한 스레드만 쓴다. `doocom_printed_free`로 돌려준다.
 */
typedef struct DoocomPrinted DoocomPrinted;

typedef struct DoocomRoom DoocomRoom;

/**
 * 연 문서 하나
 */
typedef struct DoocomSession DoocomSession;

/**
 * 한 순간의 문서. 세션과 달리 어느 스레드에서 써도 된다.
 */
typedef struct DoocomSnapshot DoocomSnapshot;

/**
 * 사건을 받는 함수: `doocom_assist::Event`의 JSON과, 부를 때 준 `user`. 다른 스레드에서 불리고, JSON은 부르는 동안만 살아 있다.
 */
typedef void (*_Nullable DoocomTold)(const char*_Nullable , void*_Nullable );

/**
 * PDF의 바이트에서 글을 뽑는 함수. `malloc`한 UTF-8 문자열이나 null을 돌려준다. 다른 스레드에서 불린다.
 */
typedef char *_Nullable (*_Nullable DoocomPdfText)(const uint8_t *_Nullable bytes, uintptr_t count);

/**
 * 그림의 바이트를 PNG나 JPEG로 바꾸는 함수. `malloc`한 바이트와 그 수, 또는 null을 돌려준다. 다른 스레드에서 불린다.
 */
typedef uint8_t *_Nullable (*_Nullable DoocomPicture)(const uint8_t *_Nullable bytes,
                                                      uintptr_t count,
                                                      uintptr_t *_Nullable made);

/**
 * 쪽의 왼쪽 위에서 잰 네모(포인트)
 */
typedef struct DoocomRect {
  double x;
  double y;
  double width;
  double height;
} DoocomRect;

/**
 * 진행을 받는 함수: 그린 수, 모든 수, 부를 때 준 `user`. 거짓을 주면 그만둔다. PDF를 만드는 스레드에서 불린다.
 */
typedef bool (*_Nullable DoocomProgress)(uintptr_t, uintptr_t, void*_Nullable );

typedef struct DoocomPlace {
  /**
   * 0부터 센 쪽
   */
  uintptr_t page;
  struct DoocomRect rect;
} DoocomPlace;

/**
 * 문단 안의 범위(UTF-16 단위)
 */
typedef struct DoocomRange {
  uintptr_t start;
  uintptr_t end;
} DoocomRange;

/**
 * 그림을 떼어 낸다. `object`는 그림이나 묶음의 주소이고, null이면 문서의 모든 그림이다. 세션의 스레드에서 부른다. 실패하면 null이고 `error`에 까닭을 넣는다.
 *
 * # Safety
 * `object`는 0으로 끝나는 문자열이거나 null, `error`는 쓸 수 있는 자리여야 한다.
 */
struct DoocomAlbum *_Nullable doocom_album(struct DoocomSession *_Nonnull session,
                                           const char *_Nullable object,
                                           char *_Nullable *_Nullable error);

/**
 * 다른 스레드가 쓰고 있지 않을 때 부른다.
 *
 * # Safety
 * `album`은 `doocom_album`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_album_free(struct DoocomAlbum *_Nullable album);

/**
 * 무엇이 들었는가: `{"pictures": [{"at", "page", "format", "width", "height", "drawn", "name", "drawn_name"}], "skipped": [{"at", "reason"}]}`. `name`은 `document`에서 온 것임을 알 수 있는 파일 이름이다. `drawn`이면 Mac의 다른 앱이 열지 못하는 옛 그림이고, PNG로 만들 때의 이름이 `drawn_name`이다.
 *
 * # Safety
 * `document`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_album_told(const struct DoocomAlbum *_Nonnull album,
                                  const char *_Nullable document);

/**
 * `index`째 그림을 Mac의 다른 앱이 여는 꼴로 `folder`에 쓴다. 옛 그림(WMF, EMF)은 PNG로 그리고, 그리지 못하면 원본으로 두고 `kept`에 참을 넣는다. 이름은 `doocom_album_told`가 준 것이고, 있던 파일은 덮지 않는다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `folder`와 `document`는 0으로 끝나는 문자열, `kept`는 쓸 수 있는 자리여야 한다.
 */
char *_Nullable doocom_album_put(struct DoocomAlbum *_Nonnull album,
                                 uintptr_t index,
                                 const char *_Nullable folder,
                                 const char *_Nullable document,
                                 bool *_Nullable kept);

/**
 * `index`째 그림을 `path`에 쓴다. 원본 그대로이고, `drawn`이면 옛 그림(WMF, EMF)을 그린 PNG다. 있던 파일은 덮는다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_album_save(struct DoocomAlbum *_Nonnull album,
                                  uintptr_t index,
                                  bool drawn,
                                  const char *_Nullable path);

extern void free(void *_Nullable own);

/**
 * 이 Mac에 있는 AI의 도구들: `{"path", "agents": [{"kind", "program", "status", "plan", "login", "model", "effort"}]}`. `kind`는 실행 파일의 이름(`claude`, `codex`, `agy`)이고, 없으면 `program`이 null이다. `status`는 `signed_in`, `signed_out`, `unknown`이다. `model`과 `effort`는 따로 고르지 않았을 때 쓸 것이다. 로그인 셸과 도구에 묻느라 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다. `programs`는 사람이 직접 고른 실행 파일들 `{"claude": "경로"}`이거나 null이다.
 *
 * # Safety
 * `programs`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
char *_Nullable doocom_ai_find(const char *_Nullable programs);

/**
 * 이 도구에서 고를 수 있는 모델들: `[{"id", "name", "efforts": [{"level", "model"}], "is_usual", "is_older"}]`. `efforts`는 낮은 것부터고, `model`이 있으면 노력 수준을 따로 주지 않고 그 이름의 모델을 부른다. 묻지 못했으면 빈 목록이다. `kind`는 실행 파일의 이름, `program`은 찾은 실행 파일, `path`는 로그인 셸의 `PATH`, `folder`는 `doocom_desk_open`에 준 것이다. 대화를 시작하지 않아 한도를 쓰지 않지만 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다. `doocom_ai_find`와 따로인 것은, 느린 도구 하나가 셋을 찾는 일까지 늦추지 않게 하려는 것이다.
 *
 * # Safety
 * 넷 다 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_ai_models(const char *_Nullable kind,
                                 const char *_Nullable program,
                                 const char *_Nullable path,
                                 const char *_Nullable folder);

/**
 * 두컴 AI의 자리를 연다. `folder`는 앱의 자료 폴더 안에서 쓸 곳, `helper`는 `doocom` 실행 파일이다. 실패하면 null이고 `error`에 이유를 넣는다. `doocom_desk_free`로 돌려준다.
 *
 * # Safety
 * `folder`와 `helper`는 0으로 끝나는 문자열, `error`는 null이거나 쓸 수 있는 자리여야 한다.
 */
struct DoocomDesk *_Nullable doocom_desk_open(const char *_Nullable folder,
                                              const char *_Nullable helper,
                                              char *_Nullable *_Nullable error);

/**
 * 이 자리의 대화들보다 먼저 돌려줘도 된다. 마지막 대화까지 닫히면 소켓과 폴더를 지운다.
 *
 * # Safety
 * `desk`는 `doocom_desk_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_desk_free(struct DoocomDesk *_Nullable desk);

/**
 * 문서 창 하나의 대화. 실패하면 null이다. `doocom_room_free`로 돌려준다.
 *
 * # Safety
 * `user`는 대화를 돌려준 뒤에도 늦은 사건이 하나 올 수 있으므로, `tell`이 언제 어느 스레드에서 불려도 되는 것이어야 한다.
 */
struct DoocomRoom *_Nullable doocom_room_new(const struct DoocomDesk *_Nonnull desk,
                                             DoocomTold tell,
                                             void *_Nullable user);

/**
 * 대화를 닫는다. 하던 부탁은 버린다. `waits`면 AI의 프로세스가 끝날 때까지 기다린다(몇 초를 넘지 않는다). 앱이 꺼질 때 쓴다.
 *
 * # Safety
 * `room`은 `doocom_room_new`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_room_free(struct DoocomRoom *_Nullable room,
                      bool waits);

/**
 * 자료로 붙일 파일을 읽는다. 긴 문서는 오래 걸릴 수 있어 주 스레드에서 부르지 않는다. `text`가 있으면 파일 대신 그 글을 `path`의 이름으로 붙인다(PDF에서 뽑은 글). 실패하면 null이고 `error`에 이유를 넣는다. `doocom_attachment_free`로 돌려준다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열, `text`는 0으로 끝나는 문자열이거나 null, `error`는 null이거나 쓸 수 있는 자리여야 한다.
 */
struct DoocomAttachment *_Nullable doocom_attachment_open(const char *_Nullable path,
                                                          const char *_Nullable text,
                                                          char *_Nullable *_Nullable error);

/**
 * 붙인 자료의 `{"name", "size"}`. AI는 이 이름으로 부른다. 파일의 이름과 다를 수 있다(줄바꿈이 든 이름).
 */
char *_Nullable doocom_attachment_told(const struct DoocomAttachment *_Nonnull attachment);

/**
 * 부탁하는 중이어도 돌려줘도 된다.
 *
 * # Safety
 * `attachment`는 `doocom_attachment_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_attachment_free(struct DoocomAttachment *_Nullable attachment);

/**
 * 폴더의 파일 목록을 만든다. 내용은 `doocom_folder_prepare`가 읽는다. 파일이 많으면 오래 걸릴 수 있어 주 스레드에서 부르지 않는다. 실패하면 null이고 `error`에 이유를 넣는다. `doocom_folder_free`로 돌려준다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열, `error`는 null이거나 쓸 수 있는 자리여야 한다. 두 함수는 폴더를 돌려줄 때까지 어느 스레드에서 불려도 되어야 하고, 돌려준 자리는 `malloc`한 것이어야 한다.
 */
struct DoocomFolder *_Nullable doocom_folder_open(const char *_Nullable path,
                                                  DoocomPdfText pdf,
                                                  DoocomPicture picture,
                                                  char *_Nullable *_Nullable error);

/**
 * 파일들의 글을 차례로 뽑아 메모리에 둔다. 다 하거나 `doocom_folder_close`할 때까지 돌아오지 않으므로 뒤의 스레드에서 부른다. 그동안 목록을 묻거나 부탁을 보내도 된다.
 */
void doocom_folder_prepare(const struct DoocomFolder *_Nonnull folder);

/**
 * 폴더의 목록: `{"name", "files": [{"id", "path", "kind", "size", "is_on", "trouble"}], "left_out": [["까닭", 수]], "is_cut", "waiting"}`. `kind`는 `document`, `pdf`, `picture`, `text`, 까닭은 `unknown`, `large`, `link`, `package`, `not_here`, `unreadable`, `deep`이다.
 */
char *_Nullable doocom_folder_listed(const struct DoocomFolder *_Nonnull folder);

/**
 * 몇 번째 파일(0부터)을 끄거나 켠다. 다음에 보내는 부탁부터다.
 */
void doocom_folder_turn(const struct DoocomFolder *_Nonnull folder, uintptr_t file, bool is_on);

/**
 * 뽑던 일을 멈춘다. 이 뒤로는 새로 읽지 않는다.
 */
void doocom_folder_close(const struct DoocomFolder *_Nonnull folder);

/**
 * 부탁하는 중이어도 돌려줘도 된다. `doocom_folder_prepare`가 도는 동안에는 안 된다.
 *
 * # Safety
 * `folder`는 `doocom_folder_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_folder_free(struct DoocomFolder *_Nullable folder);

/**
 * 부탁을 보내고 바로 돌아온다. `ask`는 `{"kind", "program", "path", "model", "effort", "mode", "text", "name", "sees", "inside", "visible"}`이고, 답은 `{"number", "shed"}`나 `{"error"}`다. `shed`는 붙인 자료가 모두 합쳐 한도를 넘어 놓은, 앞에서 붙인 것들의 이름이다.
 *
 * # Safety
 * `ask`는 0으로 끝나는 문자열, `attachments`는 살아 있는 자료 `count`개의 자리, `folders`는 살아 있는 폴더 `folder_count`개의 자리여야 한다. 0개면 null이어도 된다.
 */
char *_Nullable doocom_room_ask(const struct DoocomRoom *_Nonnull room,
                                const struct DoocomSession *_Nonnull session,
                                const char *_Nullable ask,
                                const struct DoocomAttachment *const _Nullable *_Nullable attachments,
                                uintptr_t count,
                                const struct DoocomFolder *const _Nullable *_Nullable folders,
                                uintptr_t folder_count);

/**
 * 하던 부탁을 멈춘다. 문서에는 아무것도 들어가지 않는다.
 */
void doocom_room_stop(const struct DoocomRoom *_Nonnull room);

/**
 * 지금 문서에 넣을 결과를 다른 스레드에서 만들게 한다. 되면 `fitted`, 부딪히면 `clashed`가 온다.
 */
void doocom_room_fit(const struct DoocomRoom *_Nonnull room,
                     const struct DoocomSession *_Nonnull session);

/**
 * 만들어 둔 결과를 문서에 넣는다. 되돌리기 한 번이고, 커서와 고른 것은 그대로다.
 */
enum DoocomTaken doocom_room_take(const struct DoocomRoom *_Nonnull room,
                                  struct DoocomSession *_Nonnull session);

/**
 * 붙인 자료 하나를 이 대화에서 뺀다. 다음 부탁은 그것을 보지 않은 새 프로세스에서 시작한다. 이미 보낸 것은 거둘 수 없다. 답하는 중이거나 이름이 같은 다른 자료가 갈음했으면 거짓이다.
 */
bool doocom_room_detach(const struct DoocomRoom *_Nonnull room,
                        const struct DoocomAttachment *_Nonnull attachment);

/**
 * 붙인 폴더 하나를 이 대화에서 뺀다. `doocom_room_detach`와 같다.
 */
bool doocom_room_detach_folder(const struct DoocomRoom *_Nonnull room,
                               const struct DoocomFolder *_Nonnull folder);

/**
 * 나눈 말을 잊고 새 대화를 시작한다. 붙인 자료도 버린다. `history`는 이어 갈 대화 `[{"ask", "answer", "attached": ["이름"]}, …]`이거나 null이다.
 *
 * # Safety
 * `history`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
void doocom_room_start_over(const struct DoocomRoom *_Nonnull room,
                            const char *_Nullable history);

/**
 * AI가 고친 곳들을 확인했거나 되돌린다. `ids`는 `review` 물음이 준 것들의 배열이고, null이면 모두다. 확인은 문서를 바꾸지 않고, 되돌리기는 되돌리기 한 번이다. 답은 `{"done", "left"}`나 `{"error"}`다. `left`는 사람이 그 뒤에 고쳐 그대로 둔 수다.
 *
 * # Safety
 * `ids`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
char *_Nullable doocom_settle_review(struct DoocomSession *_Nonnull session,
                                     bool reverts,
                                     const char *_Nullable ids);

/**
 * 앞의 답이 말한 곳이 지금 어디인가. `place`는 그 답을 할 때의 주소이고, 답은 지금의 주소와 쪽 `{"at", "page"}`이거나, 없어졌으면 null이다. `room`이 기억하는 것은 마지막 답의 문서다.
 *
 * # Safety
 * `place`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_room_place(const struct DoocomRoom *_Nonnull room,
                                  struct DoocomSession *_Nonnull session,
                                  uint64_t number,
                                  const char *_Nullable place);

/**
 * 고친 것 없이 끝난 부탁에서 AI가 읽은 뒤에 사람이 글을 고친 곳들: `{"count", "spots": [{"at", "page"}]}`. `at`은 `doocom_room_place`로 푼다. 부탁이 끝나자마자 묻는다. 고친 부탁의 것은 `fitted`의 `outdated`에 있다.
 */
char *_Nullable doocom_room_outdated(const struct DoocomRoom *_Nonnull room,
                                     struct DoocomSession *_Nonnull session,
                                     uint64_t number);

/**
 * 터미널에 문을 연다. `folder`는 `doocom_desk_open`에 준 것과 같다. `tell`에는 `{"id", "wants", "name"}`이 온다. `wants`는 `list`(열린 문서의 목록을 `doocom_door_list`로), `read`(`doocom_door_give`), `edit`(`doocom_door_edit`), `put`(해 본 고침을 넣을 차례다. 사람이 쉬는 때에 `doocom_door_put`)이고, 들어주지 않으려면 `doocom_door_refuse`로 답한다. 실패하면 null이다. `doocom_door_free`로 닫는다.
 *
 * # Safety
 * `folder`는 0으로 끝나는 문자열이어야 한다. `user`는 닫은 뒤에도 늦은 말이 하나 올 수 있으므로, `tell`이 언제 어느 스레드에서 불려도 되는 것이어야 한다.
 */
struct DoocomDoor *_Nullable doocom_door_open(const char *_Nullable folder,
                                              DoocomTold tell,
                                              void *_Nullable user);

/**
 * 문을 닫는다. 기다리던 것들은 연결이 끊긴다.
 *
 * # Safety
 * `door`는 `doocom_door_open`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_door_free(struct DoocomDoor *_Nullable door);

/**
 * 열린 문서들의 JSON 배열로 답한다.
 *
 * # Safety
 * `documents`는 0으로 끝나는 문자열이어야 한다.
 */
void doocom_door_list(const struct DoocomDoor *_Nonnull door,
                      uint64_t id,
                      const char *_Nullable documents);

/**
 * 거절한다. `is_wrong`이면 부른 말이 틀린 것이고, 아니면 지금 할 수 없는 일이다.
 *
 * # Safety
 * `told`는 0으로 끝나는 문자열이어야 한다.
 */
void doocom_door_refuse(const struct DoocomDoor *_Nonnull door,
                        uint64_t id,
                        bool is_wrong,
                        const char *_Nullable told);

/**
 * 지금 문서를 암호를 풀어 내준다. `window`는 창마다 다른 말이고 `name`은 부른 쪽에 보일 이름이다. 읽어도 되는 문서에만 부른다.
 *
 * # Safety
 * `window`와 `name`은 0으로 끝나는 문자열이어야 한다.
 */
void doocom_door_give(const struct DoocomDoor *_Nonnull door,
                      uint64_t id,
                      const char *_Nullable window,
                      const char *_Nullable name,
                      const struct DoocomSession *_Nonnull session);

/**
 * 부른 쪽이 보고 있던 문서에서 명령들을 해 본다. 되면 `put`이 온다. 안 되면 이 안에서 답한다.
 *
 * # Safety
 * `window`는 0으로 끝나는 문자열이어야 한다.
 */
void doocom_door_edit(const struct DoocomDoor *_Nonnull door,
                      uint64_t id,
                      const char *_Nullable window);

/**
 * 해 본 고침을 문서에 넣고 부른 쪽에 답한다. 거짓이면 지금은 넣을 수 없는 때이니 조금 뒤에 다시 부른다.
 */
bool doocom_door_put(const struct DoocomDoor *_Nonnull door,
                     uint64_t id,
                     struct DoocomSession *_Nonnull session);

/**
 * 확정된 글자를 넣는다. `seconds`는 이벤트의 시각(컴퓨터가 켜진 뒤로 흐른 초)이다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `text`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_type_text(struct DoocomSession *_Nonnull session,
                                 const char *_Nullable text,
                                 double seconds);

/**
 * 커서가 있는 문단의 `start`에서 `end`까지(UTF-16)를 바꿔 친다. 입력기가 방금 넣은 글자를 고쳐 넣을 때 쓴다. `erasing`이면 지우기 글쇠로 자모를 뺀 것이라 이어 지운 것과, 아니면 이어 친 것과 한 번에 되돌려진다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `text`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_type_over(struct DoocomSession *_Nonnull session,
                                 uintptr_t start,
                                 uintptr_t end,
                                 const char *_Nullable text,
                                 double seconds,
                                 bool erasing);

/**
 * 조합 중인 글자를 바꾼다. 빈 글이면 조합을 버린다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `text`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_set_composing(struct DoocomSession *_Nonnull session,
                                     const char *_Nullable text,
                                     double seconds);

/**
 * 조합 중이던 글자를 그대로 확정한다.
 */
void doocom_commit_composing(struct DoocomSession *_Nonnull session);

/**
 * 조합 중인 글자의 길이(UTF-16 단위). 조합 중이 아니면 0이다.
 */
uintptr_t doocom_composing_length(struct DoocomSession *_Nonnull session);

/**
 * 선택한 글이나 커서 옆의 한 글자를 지운다. `seconds`는 `doocom_type_text`의 것과 같고, 이어서 지운 글자는 한 번에 되돌려진다. 성공이면 null, 실패면 이유
 */
char *_Nullable doocom_delete(struct DoocomSession *_Nonnull session,
                              bool forward,
                              double seconds);

bool doocom_undo(struct DoocomSession *_Nonnull session);

bool doocom_redo(struct DoocomSession *_Nonnull session);

void doocom_move(struct DoocomSession *_Nonnull session, enum DoocomMotion motion, bool extend);

/**
 * 쪽 위의 한 점에서 가장 가까운 글자 사이로 커서를 옮긴다.
 */
void doocom_move_to_point(struct DoocomSession *_Nonnull session,
                          uintptr_t page,
                          double x,
                          double y,
                          bool extend);

void doocom_select_all(struct DoocomSession *_Nonnull session);

/**
 * 커서가 있는 문단 안에서 범위를 고른다. 입력기가 이미 있는 글을 바꿀 때(한자 변환 등) 쓴다. 자리는 UTF-16 단위다.
 */
void doocom_select_in_paragraph(struct DoocomSession *_Nonnull session,
                                uintptr_t start,
                                uintptr_t end);

/**
 * 커서가 있는 문단 안의 `offset`(UTF-16 단위)으로 커서를 옮긴다. `extend`면 고른 것의 처음을 두고 늘리거나 줄인다.
 */
void doocom_move_in_paragraph(struct DoocomSession *_Nonnull session,
                              uintptr_t offset,
                              bool extend);

/**
 * 표의 앞이나 뒤 칸의 처음으로 커서를 옮긴다(Tab). 합친 칸은 한 번만 지난다. 표 안이 아니거나 그쪽에 칸이 없으면 거짓이다.
 */
bool doocom_step_cell(struct DoocomSession *_Nonnull session,
                      bool forward);

/**
 * 화면에 보이는 쪽을 알린다. 머리말처럼 쪽마다 되풀이하는 글에 들어갈 때 여기서 가장 가까운 쪽에 커서를 보인다.
 */
void doocom_look_at(struct DoocomSession *_Nonnull session,
                    uintptr_t page);

/**
 * 쪽 위의 한 점을 두 번 눌렀을 때, 거기 머리말·꼬리말·바탕쪽의 글이 있으면 그 안에 커서를 두고 참을 준다. 배포용 문서면 거짓이다.
 */
bool doocom_enter_repeated(struct DoocomSession *_Nonnull session,
                           uintptr_t page,
                           double x,
                           double y);

/**
 * 머리말·꼬리말·바탕쪽에서 본문의 있던 자리로 나온다. 본문에 있었으면 거짓이다.
 */
bool doocom_leave_repeated(struct DoocomSession *_Nonnull session);

/**
 * 낱말이나 줄을 지우는 글쇠가 커서를 옮기며 고른 글을 지운다. 그 사이에 달린 떠 있는 개체는 남긴다. 성공이면 null, 실패면 이유
 */
char *_Nullable doocom_delete_passed(struct DoocomSession *_Nonnull session);

/**
 * 고른 글 없이 글자 모양을 바꾼다. 커서를 옮기기 전에 이어서 치는 글이 이 모양을 갖는다. `set`은 `char.format`의 `set`과 같은 JSON이다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `set`은 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_set_typing_format(struct DoocomSession *_Nonnull session,
                                         const char *_Nullable set);

/**
 * 쪽 위의 한 점을 눌러 그림이나 도형을 고른다. 글상자는 테두리를 눌러야 고른다. 고른 것이 없으면 거짓이고, 그때는 `doocom_move_to_point`로 커서를 옮긴다.
 */
bool doocom_select_object_at(struct DoocomSession *_Nonnull session,
                             uintptr_t page,
                             double x,
                             double y);

/**
 * F5. 셀 블록이 없으면 커서가 있는 칸을 고르고, 이미 있으면 표 전체로 넓힌다. 표 안이 아니면 거짓이다.
 */
bool doocom_select_block(struct DoocomSession *_Nonnull session);

/**
 * 셀 블록을 옆 칸으로 옮긴다. `extend`면 처음 고른 칸을 두고 늘린다. 셀 블록이 없거나 그쪽에 칸이 없으면 거짓이다.
 */
bool doocom_move_cells(struct DoocomSession *_Nonnull session,
                       enum DoocomMotion motion,
                       bool extend);

/**
 * 표의 칸들을 고른다. `cells`는 `r1c1:r2c3` 꼴이고, null이면 표 전체다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `table`은 0으로 끝나는 문자열, `cells`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
char *_Nullable doocom_select_cells(struct DoocomSession *_Nonnull session,
                                    const char *_Nullable table,
                                    const char *_Nullable cells);

/**
 * 작업 기록이 달라질 때마다 달라지는 수. `doocom_recorded`는 되돌리거나 이어 쳐도 그대로다.
 */
uint64_t doocom_history_version(const struct DoocomSession *_Nonnull session);

/**
 * 작업 기록의 JSON: `{"steps": [{"id", "name", "at", "kind", "is_undone", "is_now", "saved", "taken"}], "dropped": [{"id", "count", "at", "by_travel"}], "left_behind": {"lost", "in_file"}}`. `left_behind`는 목록에서 지난 때로 가 있는 동안 그 뒤에 있는 줄의 수다. `lost`는 파일에도 없어 닫으면 사라지고, `in_file`은 저장한 파일에는 있다. `kind`는 `opened`, `oldest`, `done` 가운데 하나고 맨 앞은 늘 `done`이 아니다. `at`과 `saved`는 1970년부터의 밀리초다. `taken`은 두컴 AI가 한 일이면 그 부탁이 고친 곳의 수고, 아니면 null이다. 버린 작업은 새것부터다.
 */
char *_Nullable doocom_history(const struct DoocomSession *_Nonnull session);

/**
 * 작업 기록의 한 줄에서 한 일: `{"page", "kind", "text", "was"}`. `kind`는 `text`, `look`, `object`, `setting`이다. `text`는 지금 것이고 `was`는 옛것이다. 개체면 `table`, `picture` 같은 갈래고, 모양만 바꿨으면 `text`는 그 문단의 처음이다. 없는 번호면 null이다. 쪽을 물으므로 배치가 없으면 만든다.
 */
char *_Nullable doocom_history_detail(struct DoocomSession *_Nonnull session,
                                      uint64_t id);

/**
 * 작업 기록의 이 줄까지 한 문서로 간다. 되돌리거나 다시 실행하기를 그만큼 되풀이한 것과 같다. 이미 거기거나 없는 번호면 거짓이다.
 */
bool doocom_travel(struct DoocomSession *_Nonnull session,
                   uint64_t id);

/**
 * 버린 작업을 되살린다. 새 기록이 되어 다시 되돌릴 수 있다.
 */
bool doocom_restore_dropped(struct DoocomSession *_Nonnull session, uint64_t id);

/**
 * 지금 문서를 작업 기록의 이 줄과 견주기 시작한다. `saved`면 번호 대신 마지막으로 저장한 때다. 문서는 그대로고 `comparison`과 `comparison_marks` 물음이 달라진 곳을 답한다. 없는 때면 거짓이고 앞서 견주던 것이 남는다.
 */
bool doocom_compare(struct DoocomSession *_Nonnull session,
                    uint64_t id,
                    bool saved);

/**
 * 지금 문서를 다른 파일의 문서와 견주기 시작한다. 보기만 하고 곳마다 되돌리지 않는다. `other`는 이 함수가 끝나면 없애도 된다.
 */
void doocom_compare_file(struct DoocomSession *_Nonnull session,
                         const struct DoocomSession *_Nonnull other);

void doocom_end_comparing(struct DoocomSession *_Nonnull session);

/**
 * 견주어 찾은 곳을 그때의 것으로 되돌린다. `ids`는 `comparison` 물음이 준 것들의 배열이다. 되돌리기 한 번이고, 답은 `{"done", "left"}`나 `{"error"}`다.
 *
 * # Safety
 * `ids`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_revert_compared(struct DoocomSession *_Nonnull session,
                                       const char *_Nullable ids);

/**
 * 지금 문서를 인쇄할 쪽들을 떼어 낸다. 세션의 스레드에서 부른다. 조합 중인 글자는 확정된다. 내부 오류가 나면 null이다. 받은 것은 `doocom_printed_free`로 돌려준다.
 */
struct DoocomPrinted *_Nullable doocom_printed(struct DoocomSession *_Nonnull session);

/**
 * 세션보다 먼저 돌려주든 나중에 돌려주든 된다. 다른 스레드가 쓰고 있지 않을 때 부른다.
 *
 * # Safety
 * `printed`는 `doocom_printed`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_printed_free(struct DoocomPrinted *_Nullable printed);

uintptr_t doocom_printed_count(const struct DoocomPrinted *_Nonnull printed);

/**
 * 쪽(0부터)의 크기. 없는 쪽이면 모두 0이다.
 */
struct DoocomRect doocom_printed_size(const struct DoocomPrinted *_Nonnull printed, uintptr_t page);

/**
 * 쪽(0부터)의 내용을 그린다. 그림판의 약속은 `doocom_draw_page`와 같다.
 *
 * # Safety
 * `context`는 살아 있는 `CGContextRef`여야 한다.
 */
void doocom_printed_draw(struct DoocomPrinted *_Nonnull printed,
                         uintptr_t page,
                         const void *_Nullable context);

/**
 * 쪽 하나(0부터)를 PNG로 `path`에 내보낸다. `dpi`는 1인치의 점 수다. 있던 파일은 덮는다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_printed_png(struct DoocomPrinted *_Nonnull printed,
                                   uintptr_t page,
                                   double dpi,
                                   const char *_Nullable path);

/**
 * 모든 쪽을 PDF 하나로 `path`에 내보낸다. 있던 파일은 덮는다. 성공이면 null, 실패하거나 그만두었으면 이유. 그만두면 파일을 만들지 않는다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_printed_pdf(struct DoocomPrinted *_Nonnull printed,
                                   const char *_Nullable path,
                                   DoocomProgress progress,
                                   void *_Nullable user);

/**
 * 등록된 모든 명령: `[{"id", "title", "description", "example", "schema"}]`
 */
char *_Nullable doocom_commands(void);

/**
 * 문서에게 묻는다. `params`는 JSON이거나 null이다. 결과도 JSON이고, 실패하면 `{"error": "이유"}`다. 물음의 이름과 답의 꼴은 `Session::query`에 있고, 화면만 묻는 것들을 여기서 더한다.
 *
 * - `formats`: 고른 곳의 글자·문단 모양, 스타일, 문단 머리(`Session::selected_formats`)
 * - `place`: 커서가 있는 구역·줄·칸과 고른 범위의 주소. 줄은 본문이면 `line_numbers`의 번호이고, 표의 칸이나 각주나 머리말 안이면 그 글의 몇 번째 줄인가다
 * - `line_numbers` `{"page"}`(0부터): 그 쪽의 본문 줄마다 `[{"number", "left", "room", "baseline"}]`(포인트). `left`는 단의 왼쪽 끝이고, `room`은 거기서 앞 단이나 종이의 끝까지 빈 폭이다
 * - `paper` `{"page"}`: 쪽의 용지와 여백(포인트). `body`는 본문이 실제로 놓인 네모이고, `mirrored`는 맞쪽 편집이라 왼쪽과 오른쪽 여백이 바뀐 쪽이다
 * - `pictures_in` `{"object"}`: 이 개체에서 꺼낼 수 있는 그림의 수와, 하나도 꺼낼 수 없는 까닭 `{"count", "reason"}`. 그림이 없는 개체면 0과 null이다
 * - `column`: 커서가 든 단이나 칸의 왼쪽 끝과 너비(포인트)
 * - `areas` `{"from", "to"}`: 범위를 덮는 네모들(포인트)
 * - `comparison`: 견주고 있는 때와 달라진 곳들. `review`와 같은 꼴에 `skipped`(파일끼리 견주며 뺀, 보이지 않는 차이의 수)와 `is_unrelated`(같은 글이 거의 없는가)가 더 있다. 달라진 것이 없으면 `spots`가 비어 있고, 견주지 않으면 null이다. `comparison_marks`는 `review_marks`와 같은 꼴로 그 자리를 준다
 * - `review_marks` `{"pages": [처음, 끝]}`(0부터): 그 쪽들에 보이는 AI의 고침 `[{"id", "number", "kind", "line", "inside", "starts", "written", "words", "cut", "lines", "rows", "gone", "changes"}]`. `words`는 새로 쓴 글이 든 낱말의 전체다. `rows`는 바뀐 글이 놓인 줄마다 `{"at", "inside", "written", "changes"}`로, `at`은 줄의 전체 폭이고 `inside`는 칸이나 글상자처럼 본문이 아닌 데 있는가이고 `written`이 거짓이면 글이 빠지기만 했다. `gone`은 문단이 통째로 빠진 자리마다 `{"at", "inside", "above", "changes"}`로, 남은 이웃 문단의 줄과 그 위인가다. 둘의 `changes`는 토막의 순번이고, 그 토막들은 `changes` `[{"index", "change"}]`에 있다. `line`은 처음 고친 자리가 있는 줄 전체이고(없으면 null), `inside`는 표의 칸처럼 본문이 아닌 데 있는가이고, `starts`는 문단의 처음부터 새로 썼는가이고, 자리는 저마다 `[쪽, x, y, 너비, 높이]`(포인트)다
 * - `repeated` `{"page"}`: 머리말·꼬리말·바탕쪽을 고치는 중이면 그 글이 이 쪽에서 차지한 네모 `{"kind", "at", "has_caret", "x", "y", "width", "height"}`(포인트). 그 글이 어느 쪽에도 보이지 않으면 `{"hidden": true}`, 본문을 고치는 중이거나 이 쪽에만 없으면 null이다.
 * - `text_on` `{"pages": [처음, 끝]}`: 그 쪽들에 줄이 놓인 문단 `[{"at", "page", "text"}]`. 문서에 나오는 차례고, `page`는 1부터 센다. 고치는 중인 머리말의 문단도 든다. 문서가 길어도 그 쪽들만 본다.
 * - `drawn_font` `{"name", "text", "bold"?}`: 문서의 글꼴 `name`으로 적힌 `text`의 첫 글자를 이 Mac에서 그리는 글꼴. `name`은 PostScript 이름이고, `heavy`면 이미 굵은 글꼴이다. 그릴 글꼴이 없으면 null이다.
 *
 * # Safety
 * `name`은 0으로 끝나는 문자열, `params`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
char *_Nullable doocom_query(struct DoocomSession *_Nonnull session,
                             const char *_Nullable name,
                             const char *_Nullable params);

/**
 * 주소로 고른다. 커서는 `to`에 선다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `from`과 `to`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_select(struct DoocomSession *_Nonnull session,
                              const char *_Nullable from,
                              const char *_Nullable to);

/**
 * 두 범위(`first`에서 `first_to`, `now`에서 `now_to`)를 함께 덮게 고른다. 낱말이나 문단 단위로 끌 때 쓴다. 커서는 `now`의 바깥쪽 끝에 있다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * 넷 모두 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_select_both(struct DoocomSession *_Nonnull session,
                                   const char *_Nullable first,
                                   const char *_Nullable first_to,
                                   const char *_Nullable now,
                                   const char *_Nullable now_to);

/**
 * 커서 다음(`backward`면 앞)에서 처음 맞는 곳을 고른다. 끝까지 없으면 처음부터 다시 찾는다. `query`는 `text.replace`의 `find`와 같은 JSON이고, 찾았는지를 `found`에 넣는다. 성공이면 null, 물음이 틀렸으면 이유
 *
 * # Safety
 * `query`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_find_next(struct DoocomSession *_Nonnull session,
                                 const char *_Nullable query,
                                 bool backward,
                                 bool *_Nonnull found);

/**
 * 저장할 때 걸 암호를 바꾼다. null이면 푼다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `password`는 0으로 끝나는 문자열이거나 null이어야 한다.
 */
char *_Nullable doocom_set_password(struct DoocomSession *_Nonnull session,
                                    const char *_Nullable password);

/**
 * 모든 쪽을 PDF 하나로 내보낸다. 덮어쓸지는 저장 창이 이미 물었다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_export_pdf(struct DoocomSession *_Nonnull session,
                                  const char *_Nullable path);

/**
 * 글만 텍스트나 Markdown으로 내보낸다. 담지 못하는 것이 있으면 `allow_loss`가 아닌 한 만들지 않고 `WouldLose`와 함께 `reason`에 무엇이 빠지는지 넣는다. 덮어쓸지는 저장 창이 이미 물었다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열, `reason`은 null이거나 쓸 수 있는 자리여야 한다.
 */
enum DoocomSaved doocom_export_text(struct DoocomSession *_Nonnull session,
                                    const char *_Nullable path,
                                    bool markdown,
                                    bool allow_loss,
                                    char *_Nullable *_Nullable reason);

/**
 * 지금 문서를 떼어 낸다. 조합 중인 글자는 빠지고, 조합은 이어진다. 배치하지 못하는 문서면 null이다.
 */
struct DoocomSnapshot *_Nullable doocom_snapshot(struct DoocomSession *_Nonnull session);

/**
 * `snapshot`을 떼어 낸 뒤에 `session`이 저장했다. 같은 글이 방금 저장한 파일을 잇는 새 사본을 준다. 앞의 것은 그대로 있다.
 */
struct DoocomSnapshot *_Nullable doocom_snapshot_following(const struct DoocomSnapshot *_Nonnull snapshot,
                                                           const struct DoocomSession *_Nonnull session);

/**
 * 작업 기록에서 `snapshot`을 뜬 때보다 앞으로 가 있는가. 거기서 새 일을 해 뒤의 것을 버렸으면 거짓이다.
 */
bool doocom_is_before(const struct DoocomSession *_Nonnull session,
                      const struct DoocomSnapshot *_Nonnull snapshot);

/**
 * 아무것도 없는 자리에 사본을 쓴다. 결과는 JSON이다: `{"rev": "되살릴 때 줄 원본의 내용", "lost": ["사본에 담지 못한 것"]}`, 실패하면 `{"error": "이유"}`
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_snapshot_write(const struct DoocomSnapshot *_Nonnull snapshot,
                                      const char *_Nullable path);

/**
 * # Safety
 * `snapshot`은 `doocom_snapshot`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_snapshot_free(struct DoocomSnapshot *_Nullable snapshot);

/**
 * 사본에서 문서를 되살린다. 고친 상태로 열리고, 저장하면 `original`을 바꾼다. 한 번도 저장하지 않은 문서였으면 `original`은 null이다. `revision`은 사본을 쓸 때 받은 `rev`이고, 원본이 그것과 다르면 저장이 막힌다. 실패하면 `doocom_open`과 같다.
 *
 * # Safety
 * `copy`와 `revision`은 0으로 끝나는 문자열, `password`와 `original`은 0으로 끝나는 문자열이거나 null, `error`와 `needs_password`는 null이거나 쓸 수 있는 자리여야 한다.
 */
struct DoocomSession *_Nullable doocom_recover(const char *_Nullable copy,
                                               const char *_Nullable password,
                                               const char *_Nullable original,
                                               const char *_Nullable revision,
                                               char *_Nullable *_Nullable error,
                                               bool *_Nullable needs_password);

/**
 * 이 헤더와 라이브러리가 맞는지 확인하는 번호. 함수의 꼴이 바뀌면 올린다.
 */
uint32_t doocom_abi_version(void);

/**
 * # Safety
 * `text`는 이 라이브러리가 준 문자열이거나 null이어야 하고, 한 번만 돌려줘야 한다.
 */
void doocom_string_free(char *_Nullable text);

/**
 * 문서를 연다. 실패하면 null을 주고, `error`가 null이 아니면 이유를 거기에 넣는다. `needs_password`에는 암호를 받아 다시 부르면 열릴 수 있는지를 넣는다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열, `password`는 0으로 끝나는 문자열이거나 null, `error`와 `needs_password`는 null이거나 쓸 수 있는 자리여야 한다.
 */
struct DoocomSession *_Nullable doocom_open(const char *_Nullable path,
                                            const char *_Nullable password,
                                            char *_Nullable *_Nullable error,
                                            bool *_Nullable needs_password);

/**
 * 새 문서를 만든다. `template`은 `doocom_templates`의 `key`이고, null이면 빈 문서다. `format`은 처음 저장할 때의 형식으로 `hwpx`나 `hwp`다. 어느 스레드에서 만들어도 되고, 만든 뒤에는 한 스레드에서만 쓴다. 실패하면 null을 주고, `error`가 null이 아니면 이유를 거기에 넣는다.
 *
 * # Safety
 * `format`은 0으로 끝나는 문자열, `template`은 그런 문자열이거나 null, `error`는 null이거나 쓸 수 있는 자리여야 한다.
 */
struct DoocomSession *_Nullable doocom_new(const char *_Nullable format,
                                           const char *_Nullable template_,
                                           char *_Nullable *_Nullable error);

/**
 * 앱에 든 템플릿들. 갤러리에 놓이는 차례다: `[{"key", "name", "about", "parts", "group"}]`
 */
char *_Nullable doocom_templates(void);

/**
 * 템플릿에서 온 문서의 첫 채울 자리로 커서를 옮긴다(`Session::go_to_first_unfilled`). `selecting`이면 안내하는 글을 고른다. 채울 곳이 없으면 거짓이다.
 */
bool doocom_go_to_first_unfilled(struct DoocomSession *_Nonnull session,
                                 bool selecting);

/**
 * 새 문서를 내놓기 전에 한 준비까지를 처음 모습으로 삼는다. 되돌리기의 기록이 비고, 고치지 않은 문서가 된다.
 */
void doocom_start_here(struct DoocomSession *_Nonnull session);

/**
 * # Safety
 * `session`은 `doocom_open`이나 `doocom_new`가 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
 */
void doocom_close(struct DoocomSession *_Nullable session);

/**
 * 지금 내용과 같은, 저장한 적 없는 새 문서. 이 문서는 그대로다. 만들지 못하면 null이다.
 */
struct DoocomSession *_Nullable doocom_duplicate(const struct DoocomSession *_Nonnull session);

/**
 * 명령들을 되돌리기 한 번으로 실행한다. `ops`는 `[{"do": 이름, "with": 인자}]`이고 주소는 모두 부르기 전의 것이다. 하나라도 실패하면 아무것도 바뀌지 않는다. `name`은 되돌리기가 말할 이름이고, null이면 첫 명령의 이름이다. 결과도 JSON이고, 실패하면 `{"error": "이유"}`다.
 *
 * # Safety
 * `ops`는 0으로 끝나는 문자열, `name`은 null이거나 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_run(struct DoocomSession *_Nonnull session,
                           const char *_Nullable ops,
                           const char *_Nullable name);

/**
 * 저장하지 않은 것이 있는가. `doocom_state`와 달리 쪽을 만들지 않아, 배치가 실패하는 문서에서도 답한다. 모르면 참이다: 고친 문서를 깨끗하다고 하면 묻지 않고 닫히고 복구본도 지워진다.
 */
bool doocom_is_modified(const struct DoocomSession *_Nonnull session);

/**
 * 되돌릴 일이 생길 때마다 달라지는 수
 */
uint64_t doocom_recorded(const struct DoocomSession *_Nonnull session);

/**
 * 연 파일이 `path`로 옮겨졌다. 이후 `doocom_save`에 null을 주면 거기에 저장한다.
 *
 * # Safety
 * `path`는 0으로 끝나는 문자열이어야 한다.
 */
void doocom_follow(struct DoocomSession *_Nonnull session,
                   const char *_Nullable path);

/**
 * 창이 보여 줄 상태: `{"modified", "can_undo", "can_redo", "page", "pages", "characters", "editable", "undo_name", "redo_name", "left_behind", "lock"}`. `left_behind`는 작업 기록에서 이전 시점으로 가 있는 동안 그 뒤에 있는 줄의 수다. `lock`은 파일의 암호와, 저장하면 그것이 어떻게 되는지다(`none`, `locked`, `will_lock`, `will_unlock`, `will_change`). 이름은 되돌리거나 다시 실행할 일의 이름이고, 없으면 null이다. 글자 수는 문서 정보처럼 표, 글상자, 주석의 글까지 세고, 배포용 문서면 `editable`이 거짓이다.
 */
char *_Nullable doocom_state(struct DoocomSession *_Nonnull session);

/**
 * 저장한다. `path`가 null이면 연 파일에, 아니면 그 자리에 저장하고 이후로는 그 파일을 편집한다. 이름의 확장자(hwpx, hwp)가 형식을 정한다. 덮어쓸지는 저장 창이 이미 물었다. 문제가 있으면 `reason`에 사용자에게 보여 줄 이유를 넣는다.
 *
 * # Safety
 * `path`는 null이거나 0으로 끝나는 문자열, `reason`은 null이거나 쓸 수 있는 자리여야 한다.
 */
enum DoocomSaved doocom_save(struct DoocomSession *_Nonnull session,
                             const char *_Nullable path,
                             bool allow_loss,
                             char *_Nullable *_Nullable reason);

/**
 * brand.toml의 내용을 JSON으로. 이름과 고지문은 이 파일에만 적는다.
 */
char *_Nullable doocom_brand(void);

/**
 * 바로 보기를 시작한다. 끝낼 때까지 다른 편집과 되돌리기는 거절된다. `name`은 받았을 때 되돌리기가 말할 이름이다. 시작하지 못했으면 거짓이고, 그때의 시도는 모두 거절된다.
 *
 * # Safety
 * `name`은 0으로 끝나는 문자열이어야 한다.
 */
bool doocom_trial_begin(struct DoocomSession *_Nonnull session,
                        const char *_Nullable name);

/**
 * 시작할 때의 문서에 명령들을 입힌 모습으로 바꾼다. 앞의 시도는 버린다. 인자와 답은 `doocom_run`과 같고, 실패하면 앞의 시도가 남는다.
 *
 * # Safety
 * `ops`는 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_trial_run(struct DoocomSession *_Nonnull session,
                                 const char *_Nullable ops);

/**
 * 고른 글이 없을 때 이어 칠 글의 모양을 시도한다. 문서는 그대로다. 성공이면 null, 실패면 이유
 *
 * # Safety
 * `set`은 0으로 끝나는 문자열이어야 한다.
 */
char *_Nullable doocom_trial_typing(struct DoocomSession *_Nonnull session,
                                    const char *_Nullable set);

/**
 * 바로 보기를 끝낸다. `accepts`면 보이는 것을 되돌리기 한 번으로 남기고, 아니면 시작하기 전으로 돌아간다. 문서가 바뀌었으면 참이다. 저장은 시도하던 것을 스스로 받으므로 그 뒤에 불러도 된다.
 */
bool doocom_trial_end(struct DoocomSession *_Nonnull session,
                      bool accepts);

uintptr_t doocom_page_count(struct DoocomSession *_Nonnull session);

/**
 * 쪽의 크기. 없는 쪽이면 모두 0이다.
 */
struct DoocomRect doocom_page_size(struct DoocomSession *_Nonnull session, uintptr_t page);

/**
 * 화면에 보일 쪽의 내용을 그린다. 인쇄에는 `doocom_printed`를 쓴다. 그림판의 원점은 쪽의 왼쪽 위여야 하고 y는 아래로, 단위는 포인트여야 한다.
 *
 * # Safety
 * `context`는 살아 있는 `CGContextRef`여야 한다.
 */
void doocom_draw_page(struct DoocomSession *_Nonnull session,
                      uintptr_t page,
                      const void *_Nullable context);

/**
 * 머리말·꼬리말·바탕쪽을 고치는 중이면, 그 글만 `page`쪽의 제자리에 그린다. 옅게 한 본문 위에 다시 그리는 것이다. 그런 글이 없으면 아무것도 그리지 않는다.
 *
 * # Safety
 * `context`는 살아 있는 `CGContextRef`여야 한다.
 */
void doocom_draw_repeated(struct DoocomSession *_Nonnull session,
                          uintptr_t page,
                          const void *_Nullable context);

/**
 * 커서를 그릴 자리. 조합 중이면 조합 중인 글자의 뒤다. 폭은 0이다.
 */
struct DoocomPlace doocom_caret(struct DoocomSession *_Nonnull session);

/**
 * 고른 글이나 칸이 있는가. 고른 개체는 세지 않는다.
 */
bool doocom_has_selection(const struct DoocomSession *_Nonnull session);

/**
 * `first_page`부터 `page_count`쪽에서, 고른 글이나 칸(`composing`이면 조합 중인 글자)을 덮는 네모들을 `out`에 `capacity`개까지 쓰고, 모두 몇 개인지 준다.
 *
 * # Safety
 * `out`은 `capacity`개를 쓸 수 있는 자리여야 한다. `capacity`가 0이면 null이어도 된다.
 */
uintptr_t doocom_selection_rects(struct DoocomSession *_Nonnull session,
                                 bool composing,
                                 uintptr_t first_page,
                                 uintptr_t page_count,
                                 struct DoocomPlace *_Nullable out,
                                 uintptr_t capacity);

/**
 * 커서가 있는 문단의 글. 컨트롤은 U+FFFC 한 글자라 자리가 어긋나지 않는다.
 */
char *_Nullable doocom_paragraph_text(struct DoocomSession *_Nonnull session);

/**
 * 커서가 있는 문단의 글에서 낱말을 찾을 때 쓰는 꼴. 자리는 그대로고, 보이지 않는 것(책갈피, 형광펜의 끝, 감춘 글)만 낱말을 끊지 않는 U+2060이다.
 */
char *_Nullable doocom_paragraph_words(struct DoocomSession *_Nonnull session);

/**
 * 커서가 있는 문단에서 커서의 자리(UTF-16 단위). 고른 것이 있으면 그 두 끝 가운데 움직이는 쪽이다.
 */
uintptr_t doocom_caret_offset(const struct DoocomSession *_Nonnull session);

/**
 * 커서가 있는 문단에서 고른 범위. 선택이 다른 문단까지 이어지면 이 문단 안의 부분만이다.
 */
struct DoocomRange doocom_paragraph_selection(struct DoocomSession *_Nonnull session);

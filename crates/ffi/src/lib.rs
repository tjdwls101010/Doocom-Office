//! L5. Swift 앱이 부르는 C ABI. 전달만 하고 판단은 `engine`이 한다.
//!
//! 규칙: 문자열은 UTF-8이고 0으로 끝난다. 여기서 준 문자열은 `doocom_string_free`로, 세션은 `doocom_close`로, 두컴 AI의 자리·대화·자료는 저마다의 `_free`로, 인쇄할 쪽들은 `doocom_printed_free`로, 그림들은 `doocom_album_free`로 돌려준다. 세션 하나는 한 번에 한 스레드만 쓴다. 좌표는 쪽의 왼쪽 위에서 잰 포인트다. 헤더는 `cargo xtask gen`이 만든다.

#![cfg(target_os = "macos")]

mod album;
mod assist;
mod boundary;
mod editing;
mod history;
mod printing;
mod query;
mod recovery;
mod session;
mod trial;
mod view;

pub use album::{DoocomAlbum, doocom_album, doocom_album_free, doocom_album_put, doocom_album_save, doocom_album_told};
pub use assist::{
    DoocomAttachment, DoocomDesk, DoocomFolder, DoocomPdfText, DoocomPicture, DoocomRoom, DoocomTaken, DoocomTold,
    doocom_ai_find, doocom_ai_models, doocom_attachment_free, doocom_attachment_open, doocom_attachment_told,
    doocom_desk_free, doocom_desk_open, doocom_folder_close, doocom_folder_free, doocom_folder_listed,
    doocom_folder_open, doocom_folder_prepare, doocom_folder_turn, doocom_room_ask, doocom_room_detach,
    doocom_room_detach_folder, doocom_room_fit, doocom_room_free, doocom_room_new, doocom_room_place,
    doocom_room_start_over, doocom_room_stop, doocom_room_take, doocom_settle_review,
};
pub use editing::{
    DoocomMotion, doocom_commit_composing, doocom_composing_length, doocom_delete, doocom_delete_passed,
    doocom_enter_repeated, doocom_leave_repeated, doocom_look_at, doocom_move, doocom_move_cells,
    doocom_move_in_paragraph, doocom_move_to_point, doocom_redo, doocom_select_all, doocom_select_block,
    doocom_select_cells, doocom_select_in_paragraph, doocom_select_object_at, doocom_set_composing,
    doocom_set_typing_format, doocom_step_cell, doocom_type_over, doocom_type_text, doocom_undo,
};
pub use history::{
    doocom_compare, doocom_compare_file, doocom_end_comparing, doocom_history, doocom_history_detail,
    doocom_history_version, doocom_restore_dropped, doocom_revert_compared, doocom_travel,
};
pub use printing::{
    DoocomPrinted, DoocomProgress, doocom_printed, doocom_printed_count, doocom_printed_draw, doocom_printed_free,
    doocom_printed_pdf, doocom_printed_png, doocom_printed_size,
};
pub use query::{
    doocom_commands, doocom_export_pdf, doocom_export_text, doocom_find_next, doocom_query, doocom_select,
    doocom_select_both, doocom_set_password,
};
pub use recovery::{
    DoocomSnapshot, doocom_is_before, doocom_recover, doocom_snapshot, doocom_snapshot_following, doocom_snapshot_free,
    doocom_snapshot_write,
};
pub use session::{
    DoocomSaved, DoocomSession, doocom_abi_version, doocom_brand, doocom_close, doocom_duplicate,
    doocom_go_to_first_unfilled, doocom_new, doocom_open, doocom_run, doocom_save, doocom_start_here, doocom_state,
    doocom_string_free, doocom_templates,
};
pub use trial::{doocom_trial_begin, doocom_trial_end, doocom_trial_run, doocom_trial_typing};
pub use view::{
    DoocomPlace, DoocomRange, DoocomRect, doocom_caret, doocom_caret_offset, doocom_draw_page, doocom_draw_repeated,
    doocom_has_selection, doocom_page_count, doocom_page_size, doocom_paragraph_selection, doocom_paragraph_text,
    doocom_paragraph_words, doocom_selection_rects,
};

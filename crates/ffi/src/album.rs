//! 문서에 든 그림을 파일로 꺼내기

use crate::{
    boundary::{error_text, give, guard, take},
    session::DoocomSession,
};
use doocom_engine::{Album, ObjectAddress};
use doocom_paint::Painter;
use serde_json::{Value, json};
use std::{ffi::c_char, path::Path};

/// 문서에 든 그림들. 떼어 낸 뒤에 문서를 고치거나 세션을 닫아도 그대로다. 한 번에 한 스레드만 쓴다. `doocom_album_free`로 돌려준다.
pub struct DoocomAlbum {
    album: Album,
    painter: Painter,
}

/// 그림을 떼어 낸다. `object`는 그림이나 묶음의 주소이고, null이면 문서의 모든 그림이다. 세션의 스레드에서 부른다. 실패하면 null이고 `error`에 까닭을 넣는다.
///
/// # Safety
/// `object`는 0으로 끝나는 문자열이거나 null, `error`는 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_album(
    session: &mut DoocomSession,
    object: *const c_char,
    error: *mut *mut c_char,
) -> *mut DoocomAlbum {
    // SAFETY: 부르는 쪽의 약속이다.
    let object = unsafe { take(object) };
    let made = guard(Err("내부 오류가 발생했다".into()), || {
        let object = object?.map(|own| ObjectAddress::try_from(own.to_owned())).transpose()?;
        let album = session
            .session
            .album(object.as_ref())
            .map_err(|error| error.to_string())?;
        let painter = Painter::new(session.session.fonts());
        Ok(DoocomAlbum { album, painter })
    });
    match made {
        Ok(own) => Box::into_raw(Box::new(own)),
        Err(reason) => {
            let reason: String = reason;
            // SAFETY: 부르는 쪽의 약속이다.
            unsafe { *error = give(reason) };
            std::ptr::null_mut()
        }
    }
}

/// 다른 스레드가 쓰고 있지 않을 때 부른다.
///
/// # Safety
/// `album`은 `doocom_album`이 준 것이거나 null이어야 하고, 이 뒤로 쓰면 안 된다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_album_free(album: *mut DoocomAlbum) {
    if !album.is_null() {
        // SAFETY: `doocom_album`이 `Box::into_raw`로 내보낸 포인터다.
        drop(unsafe { Box::from_raw(album) });
    }
}

/// 무엇이 들었는가: `{"pictures": [{"at", "page", "format", "width", "height", "drawn", "name", "drawn_name"}], "skipped": [{"at", "reason"}]}`. `name`은 `document`에서 온 것임을 알 수 있는 파일 이름이다. `drawn`이면 Mac의 다른 앱이 열지 못하는 옛 그림이고, PNG로 만들 때의 이름이 `drawn_name`이다.
///
/// # Safety
/// `document`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_album_told(album: &DoocomAlbum, document: *const c_char) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let document = unsafe { take(document) };
    give(guard("null".into(), || {
        let document = document.ok().flatten().unwrap_or_default();
        let album = &album.album;
        let pictures = album.pictures.iter().enumerate().map(|(index, own)| {
            let mut told = json!(own);
            told["drawn"] = json!(own.format.is_drawn());
            told["name"] = json!(album.file_name(index, document, own.format.extension()));
            told["drawn_name"] = json!(album.file_name(index, document, "png"));
            told
        });
        json!({ "pictures": pictures.collect::<Vec<Value>>(), "skipped": album.skipped }).to_string()
    }))
}

/// `index`째 그림을 Mac의 다른 앱이 여는 꼴로 `folder`에 쓴다. 옛 그림(WMF, EMF)은 PNG로 그리고, 그리지 못하면 원본으로 두고 `kept`에 참을 넣는다. 이름은 `doocom_album_told`가 준 것이고, 있던 파일은 덮지 않는다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `folder`와 `document`는 0으로 끝나는 문자열, `kept`는 쓸 수 있는 자리여야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_album_put(
    album: &mut DoocomAlbum,
    index: usize,
    folder: *const c_char,
    document: *const c_char,
    kept: *mut bool,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let (folder, document) = unsafe { (take(folder), take(document)) };
    let made = guard(Err("내부 오류가 발생했다".to_owned()), || {
        let folder = Path::new(folder?.ok_or("저장할 곳을 말하지 않았다")?);
        let document = document?.unwrap_or_default();
        let DoocomAlbum { album, painter } = album;
        let made = album.save_openable(painter, index, folder, document, false);
        let made = made.map_err(|error| error.to_string())?;
        let is_drawn = album.pictures.get(index).is_some_and(|own| own.format.is_drawn());
        Ok(is_drawn && made.extension().is_some_and(|own| own != "png"))
    });
    error_text(made.map(|own| {
        // SAFETY: 부르는 쪽의 약속이다.
        unsafe { *kept = own };
    }))
}

/// `index`째 그림을 `path`에 쓴다. 원본 그대로이고, `drawn`이면 옛 그림(WMF, EMF)을 그린 PNG다. 있던 파일은 덮는다. 성공이면 null, 실패면 이유
///
/// # Safety
/// `path`는 0으로 끝나는 문자열이어야 한다.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doocom_album_save(
    album: &mut DoocomAlbum,
    index: usize,
    drawn: bool,
    path: *const c_char,
) -> *mut c_char {
    // SAFETY: 부르는 쪽의 약속이다.
    let path = unsafe { take(path) };
    error_text(guard(Err("내부 오류가 발생했다".into()), || {
        let path = Path::new(path?.ok_or("저장할 곳을 말하지 않았다")?);
        let DoocomAlbum { album, painter } = album;
        match drawn {
            true => album
                .save_drawn(painter, index, path, true)
                .map_err(|error| error.to_string()),
            false => album.save(index, path, true).map_err(|error| error.to_string()),
        }
    }))
}

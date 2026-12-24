//! 이 Mac에 설치된 글꼴을 문서에 적힌 이름으로 찾는다.

use crate::face::{FontError, FontFile};
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRange, CFRetained, CFSet, CFString, CFType, CFURL, CFURLPathStyle, kCFTypeSetCallBacks,
};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontSymbolicTraits, kCTFontDisplayNameAttribute, kCTFontFamilyNameAttribute,
    kCTFontNameAttribute, kCTFontSymbolicTrait, kCTFontTraitsAttribute, kCTFontURLAttribute,
};
use std::path::PathBuf;

/// 이름은 글꼴 가족, 보이는 이름, PostScript 이름 가운데 어느 것이어도 된다. 굵은 글꼴을 찾는데 없으면 `None`이다.
pub fn by_name(name: &str, bold: bool) -> Option<Result<FontFile, FontError>> {
    // SAFETY: CoreText가 갖고 있는, 바뀌지 않는 문자열이다.
    let attributes = unsafe {
        [
            kCTFontFamilyNameAttribute,
            kCTFontDisplayNameAttribute,
            kCTFontNameAttribute,
        ]
    };
    let found = attributes
        .into_iter()
        .find_map(|attribute| best(attribute, name, bold))?;
    Some(open(&found))
}

/// 시스템이 이 글자를 그릴 때 고르는 글꼴
pub fn for_character(c: char) -> Option<FontFile> {
    let base = CFString::from_static_str("AppleSDGothicNeo-Regular");
    let text = CFString::from_str(c.encode_utf8(&mut [0; 4]));
    let range = CFRange {
        location: 0,
        length: c.len_utf16() as isize,
    };
    // CFString은 U+FEFF를 글이 아니라 바이트 차례의 표시로 보고 지운다. 빈 글에서 글꼴을 물으면 CoreText가 null을 준다.
    if text.length() != range.length {
        return None;
    }
    // SAFETY: 행렬 포인터는 null이어도 되고, 범위는 글자 하나로 된 문자열의 전체다.
    let descriptor = unsafe {
        let base = CTFont::with_name(&base, 0.0, std::ptr::null());
        base.for_string(&text, range).font_descriptor()
    };
    // 이 이름의 글꼴은 글자마다 "없음"을 뜻하는 네모를 그린다.
    open(&descriptor).ok().filter(|file| file.name() != "LastResort")
}

fn best(attribute: &CFString, name: &str, bold: bool) -> Option<CFRetained<CTFontDescriptor>> {
    let name = CFString::from_str(name);
    let bold = CTFontSymbolicTraits(if bold { CTFontSymbolicTraits::TraitBold.0 } else { 0 });
    let number = CFNumber::new_i32(bold.0 as i32);
    // SAFETY: 사전의 열쇠와 값은 문서에 적힌 종류이고, 돌려받은 값의 종류는 쓰기 전에 확인한다.
    unsafe {
        let traits = CFDictionary::from_slices(&[kCTFontSymbolicTrait], &[&*number]);
        let name: &CFType = name.as_ref();
        let traits: &CFType = traits.as_ref();
        let wanted = CFDictionary::from_slices(&[attribute, kCTFontTraitsAttribute], &[name, traits]);
        let wanted = CTFontDescriptor::with_attributes(wanted.as_opaque());
        let mut keys = [std::ptr::from_ref(attribute).cast()];
        let must = CFSet::new(None, keys.as_mut_ptr(), 1, &kCFTypeSetCallBacks)?;
        let found = wanted.matching_font_descriptor(Some(&must))?;
        let own = found
            .attribute(kCTFontTraitsAttribute)?
            .downcast::<CFDictionary>()
            .ok()?;
        let own = own.cast_unchecked::<CFString, CFType>().get(kCTFontSymbolicTrait)?;
        let own = own.downcast::<CFNumber>().ok()?.as_i64()? as u32;
        let is_bold = own & CTFontSymbolicTraits::TraitBold.0 != 0;
        (is_bold || bold.0 == 0).then_some(found)
    }
}

fn open(descriptor: &CTFontDescriptor) -> Result<FontFile, FontError> {
    let missing = || FontError("글꼴 파일의 자리를 모른다".into());
    // SAFETY: 열쇠는 CoreText가 갖고 있는 문자열이고, 돌려받은 값의 종류는 쓰기 전에 확인한다.
    let (url, name) = unsafe {
        (
            descriptor.attribute(kCTFontURLAttribute).ok_or_else(missing)?,
            descriptor.attribute(kCTFontNameAttribute).ok_or_else(missing)?,
        )
    };
    let url = url.downcast::<CFURL>().map_err(|_| missing())?;
    let name = name.downcast::<CFString>().map_err(|_| missing())?;
    let path = url
        .file_system_path(CFURLPathStyle::CFURLPOSIXPathStyle)
        .ok_or_else(missing)?;
    FontFile::installed(PathBuf::from(path.to_string()), &name.to_string())
}

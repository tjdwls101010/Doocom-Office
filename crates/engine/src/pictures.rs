//! 문서에 든 그림을 파일로 꺼내기. 넣을 때의 바이트 그대로 꺼낸다: 자르거나 색을 바꾼 그림도 고치기 전의 온전한 그림이다.

use crate::{
    address::{Address, ObjectAddress},
    files::{Origin, revision},
    inspect::Whereabouts,
    registry::CommandError,
    save_guard::{self, SaveError},
    session::Session,
    target::bad_object,
};
use doocom_model::{
    document::{Document, Section},
    object::{Object, Shape, ShapeKind},
    paragraph::Paragraph,
    position::{ParagraphPath, Position},
    protection::Protection,
    resource::{Resource, ResourceData},
    style::{BorderFillId, FromOne, Heading, ResourceId},
};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

/// 그림 파일의 형식. 문서에 적힌 확장자는 내용과 다를 때가 있어 내용으로 정한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PictureFormat {
    Png,
    Jpg,
    Bmp,
    Gif,
    Tiff,
    Webp,
    Svg,
    Pcx,
    Eps,
    Wmf,
    Emf,
}

impl PictureFormat {
    pub fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpg => "jpg",
            PictureFormat::Bmp => "bmp",
            PictureFormat::Gif => "gif",
            PictureFormat::Tiff => "tiff",
            PictureFormat::Webp => "webp",
            PictureFormat::Svg => "svg",
            PictureFormat::Pcx => "pcx",
            PictureFormat::Eps => "eps",
            PictureFormat::Wmf => "wmf",
            PictureFormat::Emf => "emf",
        }
    }

    /// 화소가 아니라 그리는 명령으로 된 옛 그림인가. Mac의 다른 앱은 열지 못한다.
    pub fn is_drawn(self) -> bool {
        matches!(self, PictureFormat::Wmf | PictureFormat::Emf)
    }

    /// 머리만 보고 화소의 수를 읽을 수 있어야 하는 형식인가. 읽히지 않으면 잘렸거나 깨진 것이다.
    fn is_measured(self) -> bool {
        use PictureFormat::{Bmp, Gif, Jpg, Png, Webp};
        matches!(self, Png | Jpg | Bmp | Gif | Webp)
    }

    fn of(bytes: &[u8]) -> Option<Self> {
        let starts = |own: &[u8]| bytes.starts_with(own);
        let word = |at: usize| Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        Some(match bytes {
            _ if starts(b"\x89PNG\r\n\x1a\n") => PictureFormat::Png,
            _ if starts(b"\xff\xd8\xff") => PictureFormat::Jpg,
            _ if starts(b"GIF87a") || starts(b"GIF89a") => PictureFormat::Gif,
            _ if starts(b"II*\0") || starts(b"MM\0*") => PictureFormat::Tiff,
            _ if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => PictureFormat::Webp,
            _ if starts(&[1, 0, 0, 0]) && bytes.get(40..44) == Some(b" EMF") => PictureFormat::Emf,
            _ if starts(&[0xD7, 0xCD, 0xC6, 0x9A]) => PictureFormat::Wmf,
            // 앞에 붙이는 머리가 없는 WMF: 종류, 머리의 길이(9), 판
            _ if matches!(word(0), Some(1 | 2)) && word(2) == Some(9) && matches!(word(4), Some(0x100 | 0x300)) => {
                PictureFormat::Wmf
            }
            _ if starts(b"BM") => PictureFormat::Bmp,
            // 그림판의 판(0~5)과, 줄마다 이어진 값을 묶었다는 표시
            _ if matches!(bytes, [0x0A, 0..=5, 1, 1 | 2 | 4 | 8, ..]) => PictureFormat::Pcx,
            _ if starts(&[0xC5, 0xD0, 0xD3, 0xC6]) || starts(b"%!PS") => PictureFormat::Eps,
            _ => {
                let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
                let head = head.trim_start_matches('\u{feff}').trim_start();
                let is_svg = head.starts_with("<svg") || head.starts_with("<?xml") && head.contains("<svg");
                return is_svg.then_some(PictureFormat::Svg);
            }
        })
    }
}

/// 꺼낼 수 있는 그림 하나. 여러 곳에 쓰인 그림이면 처음 나온 곳이다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EmbeddedPicture {
    /// 그림이 놓인 개체의 주소. 묶음 안의 그림이면 그 묶음, 칸과 표의 배경이면 그 표다. 쪽이나 문단의 배경과 그림 글머리표는 문단의 주소이고, 쪽의 배경이면 그 구역의 첫 문단이다.
    pub at: String,
    /// 처음 보이는 쪽(1부터)
    pub page: Option<usize>,
    pub format: PictureFormat,
    /// 화소의 수. 그리는 명령으로 된 그림에는 없다.
    pub width: Option<usize>,
    pub height: Option<usize>,
    /// 이번에 꺼낸 것들에서의 순번(1부터). 파일 이름에 쓴다.
    #[serde(skip)]
    pub number: usize,
    #[serde(skip)]
    resource: ResourceId,
    /// 같은 그림인지 알아보는 값
    #[serde(skip)]
    digest: String,
}

/// 꺼낼 내용이 없는 그림
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkippedPicture {
    pub at: String,
    pub reason: String,
}

/// 문서나 개체 하나에 든 그림들. 떼어 낸 것이라 문서가 그 뒤로 바뀌거나 닫혀도 그대로고, 다른 스레드에서 파일로 만들 수 있다.
pub struct Album {
    pub pictures: Vec<EmbeddedPicture>,
    pub skipped: Vec<SkippedPicture>,
    /// 가장 큰 번호. 이름의 자릿수를 정한다.
    last: usize,
    resources: Arc<FromOne<Resource>>,
    origin: Origin,
}

impl Album {
    /// `index`째 그림의 내용
    pub fn content(&self, index: usize) -> Option<Vec<u8>> {
        let own = self.pictures.get(index)?;
        bytes_of(&self.resources, &self.origin, own.resource).ok()
    }

    /// `index`째 그림의 파일 이름: `문서-그림 01.png`
    pub fn file_name(&self, index: usize, document: &str, extension: &str) -> String {
        let number = self.pictures.get(index).map_or(index + 1, |own| own.number);
        let digits = self.last.to_string().len().max(2);
        format!("{document}-그림 {number:0digits$}.{extension}")
    }

    /// 번호를 `whole`에서의 순번으로 바꾼다. 개체를 하나씩 같은 폴더에 꺼내도 이름이 겹치지 않고, 통째로 꺼냈을 때와 같은 이름이 된다.
    pub fn number_as(&mut self, whole: &Album) {
        self.last = whole.last;
        for own in &mut self.pictures {
            let same = whole.pictures.iter().find(|other| other.digest == own.digest);
            own.number = same.map_or(own.number, |other| other.number);
        }
    }

    /// 모든 그림을 `folder`에 원본 그대로 쓰고 만든 파일들을 준다. 덮지 않기로 했는데 같은 이름의 파일이 하나라도 있으면 아무것도 만들지 않는다. 도중에 막히면 거기서 멈추고, 이미 만든 것을 함께 준다.
    pub fn save_all(
        &self,
        folder: &Path,
        document: &str,
        overwrite: bool,
    ) -> Result<Vec<PathBuf>, (Vec<PathBuf>, SaveError)> {
        let files = self.pictures.iter().enumerate();
        let files: Vec<PathBuf> = files
            .map(|(index, own)| folder.join(self.file_name(index, document, own.format.extension())))
            .collect();
        if let Some(taken) = files.iter().find(|own| !overwrite && own.symlink_metadata().is_ok()) {
            return Err((vec![], SaveError::AlreadyExists(taken.clone())));
        }
        for (index, file) in files.iter().enumerate() {
            self.save(index, file, overwrite)
                .map_err(|error| (files[..index].to_vec(), error))?;
        }
        Ok(files)
    }

    /// `index`째 그림을 원본 그대로 `file`에 쓴다.
    pub fn save(&self, index: usize, file: &Path, overwrite: bool) -> Result<(), SaveError> {
        // 없는 그림을 빈 파일로 덮지 않는다.
        let content = self.content(index).ok_or_else(|| std::io::Error::other(MISSING))?;
        save_guard::write(file, &content, overwrite)
    }
}

impl Session {
    /// 개체 하나에 든 그림들. `at`이 없으면 문서의 모든 그림을 나온 차례로 준다: 그림 개체, 도형을 채운 그림, 표와 칸과 쪽과 문단의 배경, 그림 글머리표이고, 표의 칸과 머리말과 묶음 안의 것도 든다. 같은 그림은 한 번이다. 차트와 OLE 개체는 그림이 아니다.
    pub fn album(&mut self, at: Option<&ObjectAddress>) -> Result<Album, CommandError> {
        if matches!(self.document().protection, Protection::Distribution { .. }) {
            return Err(CommandError::Refused("배포용 문서에서는 그림을 꺼낼 수 없다".into()));
        }
        let places = Whereabouts::of(self.pages());
        let document = self.document();
        let mut used = Used {
            document,
            found: vec![],
        };
        match at {
            Some(address) => {
                let at = address
                    .resolve(document)
                    .map_err(|reason| bad_object(address, reason))?;
                used.object(&at);
                if used.found.is_empty() {
                    return Err(bad_object(address, "그림이 든 개체가 아니다".into()));
                }
            }
            None => {
                for (index, section) in document.sections.iter().enumerate() {
                    used.pages(index, section);
                    for (own, paragraph) in section.paragraphs.iter().enumerate() {
                        used.paragraph(&ParagraphPath::body(index, own), paragraph);
                    }
                }
            }
        }
        let found = used.found;
        let resources = document.resources.clone();
        let (mut pictures, mut skipped) = (vec![], vec![]);
        let (mut seen, mut contents) = (HashSet::new(), HashSet::new());
        for (place, id) in found {
            if id.is_some_and(|id| !seen.insert(id)) {
                continue;
            }
            let (at, pages) = match &place {
                Place::Object(own) => (
                    ObjectAddress::of(document, own).map(|own| own.to_string()),
                    places.of_object(own),
                ),
                Place::Paragraph(own) => (Some(Address::of(document, own).to_string()), places.of_paragraph(own)),
            };
            let Some(at) = at else { continue };
            match looked(&resources, self.origin(), id) {
                Err(reason) => skipped.push(SkippedPicture { at, reason }),
                Ok(own) if contents.insert(own.digest.clone()) => pictures.push(EmbeddedPicture {
                    at,
                    page: pages.first().copied(),
                    number: pictures.len() + 1,
                    ..own
                }),
                // 붙여 넣은 그림은 같은 내용이 다른 번호로 여러 번 들어 있기도 하다.
                Ok(_) => {}
            }
        }
        let origin = self.origin().clone();
        Ok(Album {
            last: pictures.len(),
            pictures,
            skipped,
            resources,
            origin,
        })
    }
}

impl Session {
    /// 이 개체에서 꺼낼 수 있는 그림의 수. 하나도 꺼낼 수 없으면 까닭도 준다. 커서가 움직일 때마다 물어도 된다: 원본에 든 그림은 처음 한 번만 풀어 보고 그 답을 기억한다.
    pub fn pictures_in(&mut self, at: &ObjectAddress) -> (usize, Option<String>) {
        let mut used = Used {
            document: self.document(),
            found: vec![],
        };
        if let Ok(at) = at.resolve(used.document) {
            used.object(&at);
        }
        let ids: Vec<_> = used.found.into_iter().map(|(_, id)| id).collect();
        let (mut count, mut why) = (HashSet::new(), None);
        for id in ids {
            let resources = &self.document().resources;
            let token = match id.and_then(|id| resources.get(id.0)).map(|own| &own.data) {
                Some(ResourceData::Stored(token)) => Some(*token),
                _ => None,
            };
            let known = token.and_then(|token| self.looked.get(&token).cloned());
            let answer = known.unwrap_or_else(|| {
                let resources = &self.document().resources;
                let bytes = id
                    .ok_or(MISSING.into())
                    .and_then(|id| bytes_of(resources, self.origin(), id));
                bytes.and_then(|own| known_format(&own).map(|_| ()))
            });
            if let Some(token) = token {
                self.looked.insert(token, answer.clone());
            }
            match answer {
                Ok(()) => _ = count.insert(id),
                Err(reason) => why = why.or(Some(reason)),
            }
        }
        let count = count.len();
        (count, why.filter(|_| count == 0))
    }
}

/// 형식과, 화소로 된 것이면 그 크기. 꺼낼 수 없으면 까닭
fn known_format(bytes: &[u8]) -> Result<(PictureFormat, Option<imagesize::ImageSize>), String> {
    let format = PictureFormat::of(bytes);
    let size = imagesize::blob_size(bytes)
        .ok()
        .filter(|_| format.is_some_and(|own| !own.is_drawn()));
    let format = format.filter(|own| !own.is_measured() || size.is_some());
    // 크기까지만 남고 잘린 PNG는 아무 앱도 열지 못한다.
    let format = format.filter(|own| *own != PictureFormat::Png || bytes.windows(4).any(|own| own == b"IDAT"));
    Ok((format.ok_or("내용이 손상되었거나 알 수 없는 형식의 그림이다")?, size))
}

/// 자리는 아직 모르는, 내용을 들여다본 그림. 꺼낼 수 없으면 까닭
fn looked(resources: &FromOne<Resource>, origin: &Origin, id: Option<ResourceId>) -> Result<EmbeddedPicture, String> {
    let resource = id.ok_or(MISSING)?;
    let own = bytes_of(resources, origin, resource)?;
    let (format, size) = known_format(&own)?;
    Ok(EmbeddedPicture {
        at: String::new(),
        page: None,
        format,
        width: size.map(|own| own.width),
        height: size.map(|own| own.height),
        number: 0,
        resource,
        digest: revision(&own),
    })
}

enum Place {
    Object(Position),
    Paragraph(ParagraphPath),
}

/// 문서가 쓰는 그림들을 나온 차례로 모은다. 가리키는 것이 없는 그림이면 번호가 없다.
struct Used<'a> {
    document: &'a Document,
    found: Vec<(Place, Option<ResourceId>)>,
}

impl Used<'_> {
    fn background(&mut self, place: Place, fill: Option<BorderFillId>) {
        let fill = fill.and_then(|id| self.document.styles.border_fills.get(id.0));
        if let Some(image) = fill.and_then(|own| own.fill.image) {
            self.found.push((place, Some(image.image.resource)));
        }
    }

    fn pages(&mut self, index: usize, section: &Section) {
        let own = &section.setup.borders;
        for own in [&own.every, &own.even, &own.odd].into_iter().flatten() {
            self.background(Place::Paragraph(ParagraphPath::body(index, 0)), own.border_fill);
        }
    }

    fn paragraph(&mut self, path: &ParagraphPath, own: &Paragraph) {
        let styles = &self.document.styles;
        if let Some(shape) = styles.para_shape(own.para_shape) {
            self.background(Place::Paragraph(path.clone()), shape.border.fill);
            if let Heading::Bullet { bullet, .. } = &shape.heading
                && let Some(image) = styles.bullets.get(bullet.0).and_then(|own| own.image)
            {
                self.found.push((Place::Paragraph(path.clone()), Some(image.resource)));
            }
        }
        for (offset, _) in own.controls() {
            self.object(&Position {
                path: path.clone(),
                offset,
            });
        }
    }

    /// 여기 놓인 개체와 그 안의 글에 든 것
    fn object(&mut self, at: &Position) {
        let paragraph = self.document.paragraph(&at.path);
        let control = paragraph.and_then(|own| own.controls().find(|(own, _)| *own == at.offset));
        let Some((_, control)) = control else { return };
        if let Some(Object::Shape(own)) = control.object.as_deref() {
            self.shape(at, own);
        }
        if let Some(own) = control.table.as_deref() {
            let zones = own.zones.iter().map(|own| own.border_fill);
            let cells = own.cells.iter().map(|own| own.border_fill);
            for fill in [own.border_fill].into_iter().chain(zones).chain(cells) {
                self.background(Place::Object(at.clone()), fill);
            }
        }
        for (list, own) in control.lists.iter().enumerate() {
            for (index, paragraph) in own.paragraphs.iter().enumerate() {
                self.paragraph(&ParagraphPath::inside(at, list, index), paragraph);
            }
        }
    }

    fn shape(&mut self, at: &Position, own: &Shape) {
        let mut tell = |id| self.found.push((Place::Object(at.clone()), id));
        if let Some(image) = &own.fill.image {
            tell(Some(image.image.resource));
        }
        match &own.kind {
            ShapeKind::Picture(own) => tell(own.image.map(|own| own.resource)),
            ShapeKind::Group(children) => children.iter().for_each(|own| self.shape(at, own)),
            _ => {}
        }
    }
}

const MISSING: &str = "그림의 내용이 문서에 없다";

fn bytes_of(resources: &FromOne<Resource>, origin: &Origin, id: ResourceId) -> Result<Vec<u8>, String> {
    let bytes = match resources.get(id.0).map(|own| &own.data) {
        Some(ResourceData::Stored(token)) => origin.resource(*token),
        Some(ResourceData::New(own)) => Some(own.to_vec()),
        Some(ResourceData::Linked(path)) => {
            return Err(format!("문서에 넣지 않고 밖의 파일을 가리키기만 한 그림이다: {path}"));
        }
        Some(ResourceData::Missing) | None => None,
    };
    bytes.filter(|own| !own.is_empty()).ok_or_else(|| MISSING.into())
}

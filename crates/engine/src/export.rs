//! 문서를 고치지 않고 다른 꼴로 내보낸다. 화면과 같은 그리기 코드를 쓴다.

use crate::{
    files::Origin,
    pictures::Album,
    save_guard::{SaveError, write},
    session::Session,
};
use doocom_layout::{Page, Pages};
use doocom_model::{
    document::Document, protection::Protection, resource::ResourceData, source_token::SourceToken, style::ResourceId,
};
use doocom_paint::{Painter, Resources};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("{0}쪽이 없다. 이 문서는 {1}쪽까지다")]
    NoPage(usize, usize),
    /// 배포용 문서는 보기만 하게 만든 것이다. PDF는 막아 둔 복사와 인쇄를 모두 열어 준다.
    #[error("배포용 문서는 PDF로 내보낼 수 없다")]
    Distribution,
    /// 진행을 받던 쪽이 그만두라고 했다. 아무것도 만들지 않았다.
    #[error("내보내기를 중단했다")]
    Stopped,
    #[error("쪽을 그릴 수 없다: {0}")]
    Drawing(&'static str),
    #[error(transparent)]
    Save(#[from] SaveError),
}

/// 내보낸 쪽 하나
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    /// 1부터 센 쪽
    pub page: usize,
    pub file: PathBuf,
}

impl Resources for Session {
    fn data(&self, id: ResourceId) -> Option<&ResourceData> {
        self.document().resources.get(id.0).map(|own| &own.data)
    }

    fn stored(&self, token: SourceToken) -> Option<Vec<u8>> {
        self.origin().resource(token)
    }
}

/// 인쇄하거나 내보낼 쪽들과 거기에 든 그림. 떼어 낸 것이라 세션이 그 뒤로 바뀌거나 닫혀도 그대로다.
pub struct Printed {
    pages: Pages,
    document: Document,
    origin: Origin,
    /// 저장된 파일의 이름. 문서에 제목이 없으면 PDF의 제목이 된다.
    name: String,
}

impl Resources for Printed {
    fn data(&self, id: ResourceId) -> Option<&ResourceData> {
        self.document.resources.get(id.0).map(|own| &own.data)
    }

    fn stored(&self, token: SourceToken) -> Option<Vec<u8>> {
        self.origin.resource(token)
    }
}

impl Printed {
    pub fn pages(&self) -> &Pages {
        &self.pages
    }

    /// 쪽 하나(1부터)를 `file`이라는 PNG로 만든다. `painter`는 이 문서를 그리던 것을 이어 쓴다.
    pub fn render_page(
        &self,
        painter: &mut Painter,
        page: usize,
        dpi: f64,
        file: &Path,
        overwrite: bool,
    ) -> Result<(), ExportError> {
        let own = page.checked_sub(1).and_then(|index| self.pages.iter().nth(index));
        let own = own.ok_or_else(|| ExportError::NoPage(page, self.pages.iter().len()))?;
        Ok(write(file, &png(painter, own, self, dpi)?, overwrite)?)
    }

    /// 모든 쪽을 PDF 하나로. 암호 문서에서 만든 PDF에는 암호가 걸리지 않는다. 쪽을 그릴 때마다 그린 수와 모든 수로 `goes_on`을 부르고, 거짓을 주면 파일을 만들지 않고 그만둔다.
    pub fn export_pdf(
        &self,
        painter: &mut Painter,
        path: &Path,
        overwrite: bool,
        mut goes_on: impl FnMut(usize, usize) -> bool,
    ) -> Result<(), ExportError> {
        if matches!(self.document.protection, Protection::Distribution { .. }) {
            return Err(ExportError::Distribution);
        }
        let information = &self.document.information;
        // 제목이 없으면 보기 프로그램이 임시 이름이나 빈 제목을 보인다.
        let title = match information.title.trim() {
            "" => self.name.as_str(),
            title => title,
        };
        let count = self.pages.iter().len();
        let mut stopped = false;
        let pages = self.pages.iter().map(|page| &**page);
        let bytes = painter.pdf(pages, self, title, &information.author, |done| {
            stopped = !goes_on(done, count);
            !stopped
        });
        if stopped {
            return Err(ExportError::Stopped);
        }
        let bytes = bytes.ok_or(ExportError::Drawing("용지 크기가 올바르지 않다"))?;
        Ok(write(path, &bytes, overwrite)?)
    }
}

fn png(painter: &mut Painter, page: &Page, resources: &dyn Resources, dpi: f64) -> Result<Vec<u8>, ExportError> {
    let bytes = painter.png(page, resources, dpi);
    bytes.ok_or(ExportError::Drawing("용지 크기가 올바르지 않다"))
}

impl Album {
    /// `index`째 그림을 Mac의 다른 앱이 여는 꼴로 `folder`에 쓰고, 만든 파일을 준다. 옛 그림(WMF, EMF)은 PNG로 그리고, 그리지 못하면 원본을 제 확장자로 둔다. 나머지는 원본 그대로다.
    pub fn save_openable(
        &self,
        painter: &mut Painter,
        index: usize,
        folder: &Path,
        document: &str,
        overwrite: bool,
    ) -> Result<PathBuf, ExportError> {
        let own = self
            .pictures
            .get(index)
            .ok_or(ExportError::Drawing("해당 그림이 없다"))?;
        if own.format.is_drawn() {
            let file = folder.join(self.file_name(index, document, "png"));
            match self.save_drawn(painter, index, &file, overwrite) {
                Err(ExportError::Drawing(_)) => {}
                made => return made.map(|()| file),
            }
        }
        let file = folder.join(self.file_name(index, document, own.format.extension()));
        self.save(index, &file, overwrite)?;
        Ok(file)
    }

    /// `index`째 그림을 그린 PNG를 `file`에 쓴다. 원본을 열지 못하는 Mac에서 쓰라고 만드는 것이라, 그리는 명령으로 된 옛 그림(WMF, EMF)에만 쓴다.
    pub fn save_drawn(
        &self,
        painter: &mut Painter,
        index: usize,
        file: &Path,
        overwrite: bool,
    ) -> Result<(), ExportError> {
        let drawn = self.content(index).and_then(|own| painter.metafile_png(&own));
        Ok(write(
            file,
            &drawn.ok_or(ExportError::Drawing("그림의 내용이 손상되었다"))?,
            overwrite,
        )?)
    }
}

impl Session {
    /// 지금 문서를 인쇄할 쪽들을 떼어 낸다. 조합 중인 글자는 확정된다.
    pub fn printed(&mut self) -> Printed {
        Printed {
            pages: self.printed_pages(),
            document: self.document().clone(),
            origin: self.origin().clone(),
            name: self
                .path()
                .and_then(|path| path.file_stem())
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }

    /// `pages`(1부터 센 쪽)가 모두 있는가
    pub fn check_pages(&mut self, pages: &[usize]) -> Result<(), ExportError> {
        let count = self.pages().iter().len();
        match pages.iter().find(|page| !(1..=count).contains(*page)) {
            Some(missing) => Err(ExportError::NoPage(*missing, count)),
            None => Ok(()),
        }
    }

    /// 쪽 하나(1부터)를 화면에 보이는 대로 그린 PNG
    pub fn page_picture(&mut self, page: usize, dpi: f64) -> Result<Vec<u8>, ExportError> {
        self.check_pages(&[page])?;
        let pages = self.pages().clone();
        let own = pages.iter().nth(page - 1).ok_or(ExportError::NoPage(page, 0))?;
        png(&mut Painter::new(self.fonts()), own, self, dpi)
    }

    /// 화면에 보이는 대로 쪽마다 PNG 하나를 `folder`에 만든다. `pages`는 1부터 센 쪽이고 비어 있으면 모든 쪽이다. 파일의 이름은 `name-003.png` 꼴이다.
    pub fn render_pages(
        &mut self,
        pages: &[usize],
        dpi: f64,
        folder: &Path,
        name: &str,
        overwrite: bool,
    ) -> Result<Vec<Exported>, ExportError> {
        // 하나라도 없으면 아무것도 만들지 않는다.
        self.check_pages(pages)?;
        let laid_out = self.pages().clone();
        let count = laid_out.iter().len();
        let every: Vec<usize> = (1..=count).collect();
        let wanted = if pages.is_empty() { &every } else { pages };
        let mut painter = Painter::new(self.fonts());
        let mut out = vec![];
        for (index, page) in laid_out.iter().enumerate() {
            let page_number = index + 1;
            if !wanted.contains(&page_number) {
                continue;
            }
            let file = folder.join(format!("{name}-{page_number:03}.png"));
            write(&file, &png(&mut painter, page, &*self, dpi)?, overwrite)?;
            out.push(Exported {
                page: page_number,
                file,
            });
        }
        Ok(out)
    }

    /// 모든 쪽을 PDF 하나로 내보낸다. 암호 문서에서 만든 PDF에는 암호가 걸리지 않는다.
    pub fn export_pdf(&mut self, path: &Path, overwrite: bool) -> Result<(), ExportError> {
        let mut painter = Painter::new(self.fonts());
        self.printed().export_pdf(&mut painter, path, overwrite, |_, _| true)
    }
}

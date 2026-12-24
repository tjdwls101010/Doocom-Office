//! 저장소 밖에 따로 둔 차트 자료를 OLE 개체의 저장소 안으로 옮긴다. 이 형식에는 차트의 자리가 저장소 안에만 있다.

use cfb::CompoundFile;
use doocom_model::{
    document::Document,
    resource::{Resource, ResourceData},
    save,
    source_token::SourceToken,
    style::{FromOne, ResourceId},
};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

const CHART: &str = "/OOXMLChartContents";
/// 저장소의 앞에는 그 길이가 4바이트로 있다. 개발용 문서의 OLE 개체 130여 개가 모두 그렇다.
const PREFIX: usize = 4;

/// 차트가 저장소 안에 든 문서. `read`는 원본에 있는 자료를 꺼낸다. 옮기지 못한 차트는 가리키는 것을 남겨 두고 `lost`에 적는다.
pub fn settle(document: &Document, read: &dyn Fn(SourceToken) -> Option<Vec<u8>>, lost: &mut Vec<String>) -> Document {
    let mut resources = FromOne::clone(&document.resources);
    let content = |id: Option<ResourceId>| match &document.resources.get(id?.0)?.data {
        ResourceData::New(bytes) => Some(bytes.to_vec()),
        ResourceData::Stored(token) => read(*token),
        _ => None,
    };
    let settled = save::map_embedded(document, &mut |own| {
        if own.chart.is_none() {
            return;
        }
        match content(own.chart)
            .zip(content(own.resource))
            .map(|(chart, storage)| with_chart(&storage, &chart))
        {
            // 이미 같은 자료가 들어 있다.
            Some(Some(None)) => own.chart = None,
            Some(Some(Some(bytes))) => {
                own.chart = None;
                own.resource = Some(ResourceId(resources.push(Resource {
                    extension: "ole".into(),
                    data: ResourceData::New(bytes.into()),
                })));
            }
            _ => lost.push("OLE 개체의 저장소가 없는 차트의 자료".into()),
        }
    });
    Document {
        resources: Arc::new(resources),
        ..settled
    }
}

/// 차트를 바꿔 넣은 저장소. 이미 같으면 안쪽이 `None`이고, 저장소를 고칠 수 없으면 바깥이 `None`이다.
fn with_chart(storage: &[u8], chart: &[u8]) -> Option<Option<Vec<u8>>> {
    let mut file = CompoundFile::open(Cursor::new(storage.get(PREFIX..)?.to_vec())).ok()?;
    let mut old = vec![];
    if let Ok(mut stream) = file.open_stream(CHART) {
        stream.read_to_end(&mut old).ok()?;
    }
    if old == chart {
        return Some(None);
    }
    let mut stream = file.create_stream(CHART).ok()?;
    stream.write_all(chart).ok()?;
    stream.flush().ok()?;
    drop(stream);
    file.flush().ok()?;
    let bytes = file.into_inner().into_inner();
    let mut out = Vec::from(u32::try_from(bytes.len()).ok()?.to_le_bytes());
    out.extend(bytes);
    Some(Some(out))
}

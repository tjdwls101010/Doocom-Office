//! 그림

use super::{corners, figure::write_corners, size, write_line, write_size};
use crate::{
    frame::{sides, write_sides},
    header::{ResourceNames, alpha, image, write_image},
    shell::Shell,
    xml::Element,
};
use doocom_model::{
    object::{Crop, Line, Picture, Size},
    style::{Image, ImageEffect, ResourceId},
};

pub fn read(element: &Element, names: &ResourceNames) -> Picture {
    let picture = element.child("img");
    let crop = element.child("imgClip").and_then(|own| {
        let side = |name: &str| own.length(name);
        Crop::new(side("left"), side("top"), side("right"), side("bottom"))
    });
    let source = element.child("imgDim").map(|own| size(own, "dimwidth", "dimheight"));
    Picture {
        image: picture.and_then(|own| image(own, names)),
        corners: element.child("imgRect").map(corners).unwrap_or_default(),
        crop,
        source: source.filter(|size| *size != Size::default()),
        padding: element.child("inMargin").map(sides).unwrap_or_default(),
        alpha: picture.map_or(0, alpha),
        has_effects: element
            .child("effects")
            .is_some_and(|own| own.elements().next().is_some()),
    }
}

/// `line`은 테두리다. 한글은 있을 때만, 그림의 이름 바로 뒤에 적는다.
pub fn write(shell: &mut Shell, own: &Picture, line: Option<Line>) {
    if own.has_effects {
        shell.lost.push("그림의 효과(그림자·네온·부드러운 가장자리·반사)");
    }
    let name = shell.resource(own.image.map(|image| image.resource));
    let image = own.image.unwrap_or(Image {
        resource: ResourceId(0),
        brightness: 0,
        contrast: 0,
        effect: ImageEffect::Original,
    });
    write_image(&mut shell.writer, &name, image, own.alpha);
    if line.is_some() {
        write_line(shell, line);
    }
    shell.element("hp:imgRect", &[], |shell| write_corners(shell, &own.corners));
    let crop = own.crop.unwrap_or_default();
    shell.leaf(
        "hp:imgClip",
        &[
            ("left", &crop.left.0),
            ("right", &crop.right.0),
            ("top", &crop.top.0),
            ("bottom", &crop.bottom.0),
        ],
    );
    write_sides(shell, "hp:inMargin", own.padding);
    write_size(
        shell,
        "hp:imgDim",
        ["dimwidth", "dimheight"],
        own.source.unwrap_or_default(),
    );
    shell.leaf("hp:effects", &[]);
}

use std::fs::File;
use std::io::{Cursor, Write};
use std::path::Path;

use anyhow::{Context, Result};
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, Event};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Standard 16:9 slide width in EMU (1280px * 9525 EMU/px).
pub const SLIDE_WIDTH_16_9_EMU: u64 = 12_192_000;
/// Standard 16:9 slide height in EMU (720px * 9525 EMU/px).
pub const SLIDE_HEIGHT_16_9_EMU: u64 = 6_858_000;
/// Standard notes slide width in EMU (7.5 in).
pub const NOTES_WIDTH_EMU: u64 = 6_858_000;
/// Standard notes slide height in EMU (10 in).
pub const NOTES_HEIGHT_EMU: u64 = 9_144_000;

const NS_CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const NS_PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_DRAWINGML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_DOC_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PRESENTATIONML: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

const REL_OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const REL_CORE_PROPERTIES: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const REL_EXTENDED_PROPERTIES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const REL_SLIDE_MASTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
const REL_SLIDE_LAYOUT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
const REL_SLIDE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const REL_PRES_PROPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps";
const REL_VIEW_PROPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps";
const REL_TABLE_STYLES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles";

/// Builds a minimal valid 16:9 PPTX archive containing a single blank slide.
pub fn build_minimal_pptx_bytes() -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    write_minimal_pptx(&mut cursor)?;
    Ok(cursor.into_inner())
}

/// Writes a minimal valid 16:9 PPTX archive containing a single blank slide to `output_path`.
pub fn write_minimal_pptx_file(output_path: &Path) -> Result<()> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory: {}", parent.display()))?;
    }

    let mut file = File::create(output_path)
        .with_context(|| format!("failed to create PPTX file: {}", output_path.display()))?;
    write_minimal_pptx(&mut file)?;
    file.flush()?;
    Ok(())
}

fn write_minimal_pptx<W: Write + std::io::Seek>(writer: W) -> Result<()> {
    let mut zip = ZipWriter::new(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types_xml()?),
        ("_rels/.rels", root_rels_xml()?),
        ("docProps/core.xml", core_props_xml().into_bytes()),
        ("docProps/app.xml", app_props_xml().into_bytes()),
        ("ppt/presentation.xml", presentation_xml()?),
        ("ppt/_rels/presentation.xml.rels", presentation_rels_xml()?),
        ("ppt/presProps.xml", pres_props_xml().into_bytes()),
        ("ppt/viewProps.xml", view_props_xml().into_bytes()),
        ("ppt/tableStyles.xml", table_styles_xml().into_bytes()),
        ("ppt/theme/theme1.xml", theme_xml().into_bytes()),
        (
            "ppt/slideMasters/slideMaster1.xml",
            slide_master_xml().into_bytes(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            slide_master_rels_xml()?,
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml",
            slide_layout_xml().into_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            slide_layout_rels_xml()?,
        ),
        ("ppt/slides/slide1.xml", blank_slide_xml()?),
        ("ppt/slides/_rels/slide1.xml.rels", slide_rels_xml()?),
    ];

    for (path, content) in entries {
        zip.start_file(path, options)
            .with_context(|| format!("failed to start zip entry {path}"))?;
        zip.write_all(&content)
            .with_context(|| format!("failed to write zip entry {path}"))?;
    }

    zip.finish()
        .context("failed to finalize PPTX zip archive")?;
    Ok(())
}

fn new_xml_writer() -> Result<Writer<Cursor<Vec<u8>>>> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    writer.write_event(Event::Decl(BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        Some("yes"),
    )))?;
    Ok(writer)
}

fn write_relationships(rels: &[(&str, &str, &str)]) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut root = BytesStart::new("Relationships");
    root.push_attribute(("xmlns", NS_PACKAGE_RELS));
    writer.write_event(Event::Start(root))?;

    for &(id, rel_type, target) in rels {
        let mut rel = BytesStart::new("Relationship");
        rel.push_attribute(("Id", id));
        rel.push_attribute(("Type", rel_type));
        rel.push_attribute(("Target", target));
        writer.write_event(Event::Empty(rel))?;
    }

    writer.write_event(Event::End(BytesEnd::new("Relationships")))?;
    Ok(writer.into_inner().into_inner())
}

fn content_types_xml() -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut types = BytesStart::new("Types");
    types.push_attribute(("xmlns", NS_CONTENT_TYPES));
    writer.write_event(Event::Start(types))?;

    for (ext, content_type) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        let mut el = BytesStart::new("Default");
        el.push_attribute(("Extension", ext));
        el.push_attribute(("ContentType", content_type));
        writer.write_event(Event::Empty(el))?;
    }

    for (part_name, content_type) in [
        (
            "/ppt/presentation.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        ),
        (
            "/ppt/slideMasters/slideMaster1.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml",
        ),
        (
            "/ppt/slideLayouts/slideLayout1.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml",
        ),
        (
            "/ppt/slides/slide1.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
        ),
        (
            "/ppt/theme/theme1.xml",
            "application/vnd.openxmlformats-officedocument.theme+xml",
        ),
        (
            "/ppt/presProps.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml",
        ),
        (
            "/ppt/viewProps.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml",
        ),
        (
            "/ppt/tableStyles.xml",
            "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml",
        ),
        (
            "/docProps/core.xml",
            "application/vnd.openxmlformats-package.core-properties+xml",
        ),
        (
            "/docProps/app.xml",
            "application/vnd.openxmlformats-officedocument.extended-properties+xml",
        ),
    ] {
        let mut el = BytesStart::new("Override");
        el.push_attribute(("PartName", part_name));
        el.push_attribute(("ContentType", content_type));
        writer.write_event(Event::Empty(el))?;
    }

    writer.write_event(Event::End(BytesEnd::new("Types")))?;
    Ok(writer.into_inner().into_inner())
}

fn root_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[
        ("rId1", REL_OFFICE_DOCUMENT, "ppt/presentation.xml"),
        ("rId2", REL_CORE_PROPERTIES, "docProps/core.xml"),
        ("rId3", REL_EXTENDED_PROPERTIES, "docProps/app.xml"),
    ])
}

fn presentation_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[
        ("rId1", REL_SLIDE_MASTER, "slideMasters/slideMaster1.xml"),
        ("rId2", REL_SLIDE, "slides/slide1.xml"),
        ("rId3", REL_THEME, "theme/theme1.xml"),
        ("rId4", REL_PRES_PROPS, "presProps.xml"),
        ("rId5", REL_VIEW_PROPS, "viewProps.xml"),
        ("rId6", REL_TABLE_STYLES, "tableStyles.xml"),
    ])
}

fn slide_master_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[
        ("rId1", REL_SLIDE_LAYOUT, "../slideLayouts/slideLayout1.xml"),
        ("rId2", REL_THEME, "../theme/theme1.xml"),
    ])
}

fn slide_layout_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[("rId1", REL_SLIDE_MASTER, "../slideMasters/slideMaster1.xml")])
}

fn slide_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[("rId1", REL_SLIDE_LAYOUT, "../slideLayouts/slideLayout1.xml")])
}

fn presentation_xml() -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut pres = BytesStart::new("p:presentation");
    pres.push_attribute(("xmlns:a", NS_DRAWINGML));
    pres.push_attribute(("xmlns:r", NS_DOC_RELS));
    pres.push_attribute(("xmlns:p", NS_PRESENTATIONML));
    pres.push_attribute(("saveSubsetFonts", "1"));
    writer.write_event(Event::Start(pres))?;

    writer.write_event(Event::Start(BytesStart::new("p:sldMasterIdLst")))?;
    let mut master_id = BytesStart::new("p:sldMasterId");
    master_id.push_attribute(("id", "2147483648"));
    master_id.push_attribute(("r:id", "rId1"));
    writer.write_event(Event::Empty(master_id))?;
    writer.write_event(Event::End(BytesEnd::new("p:sldMasterIdLst")))?;

    writer.write_event(Event::Start(BytesStart::new("p:sldIdLst")))?;
    let mut slide_id = BytesStart::new("p:sldId");
    slide_id.push_attribute(("id", "256"));
    slide_id.push_attribute(("r:id", "rId2"));
    writer.write_event(Event::Empty(slide_id))?;
    writer.write_event(Event::End(BytesEnd::new("p:sldIdLst")))?;

    let cx = SLIDE_WIDTH_16_9_EMU.to_string();
    let cy = SLIDE_HEIGHT_16_9_EMU.to_string();
    let mut sld_sz = BytesStart::new("p:sldSz");
    sld_sz.push_attribute(("cx", cx.as_str()));
    sld_sz.push_attribute(("cy", cy.as_str()));
    sld_sz.push_attribute(("type", "screen16x9"));
    writer.write_event(Event::Empty(sld_sz))?;

    let notes_cx = NOTES_WIDTH_EMU.to_string();
    let notes_cy = NOTES_HEIGHT_EMU.to_string();
    let mut notes_sz = BytesStart::new("p:notesSz");
    notes_sz.push_attribute(("cx", notes_cx.as_str()));
    notes_sz.push_attribute(("cy", notes_cy.as_str()));
    writer.write_event(Event::Empty(notes_sz))?;

    writer.write_event(Event::End(BytesEnd::new("p:presentation")))?;
    Ok(writer.into_inner().into_inner())
}

fn blank_slide_xml() -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut sld = BytesStart::new("p:sld");
    sld.push_attribute(("xmlns:a", NS_DRAWINGML));
    sld.push_attribute(("xmlns:r", NS_DOC_RELS));
    sld.push_attribute(("xmlns:p", NS_PRESENTATIONML));
    writer.write_event(Event::Start(sld))?;

    writer.write_event(Event::Start(BytesStart::new("p:cSld")))?;
    writer.write_event(Event::Start(BytesStart::new("p:spTree")))?;

    writer.write_event(Event::Start(BytesStart::new("p:nvGrpSpPr")))?;
    let mut c_nv_pr = BytesStart::new("p:cNvPr");
    c_nv_pr.push_attribute(("id", "1"));
    c_nv_pr.push_attribute(("name", ""));
    writer.write_event(Event::Empty(c_nv_pr))?;
    writer.write_event(Event::Empty(BytesStart::new("p:cNvGrpSpPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvGrpSpPr")))?;

    writer.write_event(Event::Start(BytesStart::new("p:grpSpPr")))?;
    writer.write_event(Event::Start(BytesStart::new("a:xfrm")))?;
    let mut off = BytesStart::new("a:off");
    off.push_attribute(("x", "0"));
    off.push_attribute(("y", "0"));
    writer.write_event(Event::Empty(off))?;
    let mut ext = BytesStart::new("a:ext");
    ext.push_attribute(("cx", "0"));
    ext.push_attribute(("cy", "0"));
    writer.write_event(Event::Empty(ext))?;
    let mut ch_off = BytesStart::new("a:chOff");
    ch_off.push_attribute(("x", "0"));
    ch_off.push_attribute(("y", "0"));
    writer.write_event(Event::Empty(ch_off))?;
    let mut ch_ext = BytesStart::new("a:chExt");
    ch_ext.push_attribute(("cx", "0"));
    ch_ext.push_attribute(("cy", "0"));
    writer.write_event(Event::Empty(ch_ext))?;
    writer.write_event(Event::End(BytesEnd::new("a:xfrm")))?;
    writer.write_event(Event::End(BytesEnd::new("p:grpSpPr")))?;

    writer.write_event(Event::End(BytesEnd::new("p:spTree")))?;
    writer.write_event(Event::End(BytesEnd::new("p:cSld")))?;

    writer.write_event(Event::Start(BytesStart::new("p:clrMapOvr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:masterClrMapping")))?;
    writer.write_event(Event::End(BytesEnd::new("p:clrMapOvr")))?;

    writer.write_event(Event::End(BytesEnd::new("p:sld")))?;
    Ok(writer.into_inner().into_inner())
}

fn core_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>rust-pptx Minimal Deck</dc:title><dc:creator>rust-pptx</dc:creator><cp:revision>1</cp:revision></cp:coreProperties>"#.to_string()
}

fn app_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Application>rust-pptx</Application><PresentationFormat>On-screen Show (16:9)</PresentationFormat><Slides>1</Slides><Notes>0</Notes><HiddenSlides>0</HiddenSlides><MMClips>0</MMClips><ScaleCrop>false</ScaleCrop><LinksUpToDate>false</LinksUpToDate><SharedDoc>false</SharedDoc><HyperlinksChanged>false</HyperlinksChanged><AppVersion>16.0000</AppVersion></Properties>"#.to_string()
}

fn pres_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentationPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#.to_string()
}

fn view_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr><p:slideViewPr><p:cSldViewPr><p:cViewPr varScale="1"><p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale><p:origin x="0" y="0"/></p:cViewPr></p:cSldViewPr></p:slideViewPr></p:viewPr>"#.to_string()
}

fn table_styles_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>"#.to_string()
}

fn slide_master_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#.to_string()
}

fn slide_layout_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1"><p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#.to_string()
}

fn theme_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#.to_string()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use quick_xml::Reader;
    use zip::ZipArchive;

    use super::*;

    #[test]
    fn builds_valid_minimal_pptx_zip_with_well_formed_xml() {
        let bytes = build_minimal_pptx_bytes().expect("build minimal pptx");
        assert!(
            bytes.starts_with(b"PK\x03\x04"),
            "must start with ZIP magic"
        );

        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open zip archive");
        let expected_entries = [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "docProps/app.xml",
            "ppt/presentation.xml",
            "ppt/_rels/presentation.xml.rels",
            "ppt/presProps.xml",
            "ppt/viewProps.xml",
            "ppt/tableStyles.xml",
            "ppt/theme/theme1.xml",
            "ppt/slideMasters/slideMaster1.xml",
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            "ppt/slideLayouts/slideLayout1.xml",
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            "ppt/slides/slide1.xml",
            "ppt/slides/_rels/slide1.xml.rels",
        ];

        assert_eq!(archive.len(), expected_entries.len());

        for name in expected_entries {
            let mut file = archive
                .by_name(name)
                .unwrap_or_else(|e| panic!("missing entry {name}: {e}"));
            let mut xml = String::new();
            file.read_to_string(&mut xml)
                .unwrap_or_else(|e| panic!("failed reading {name}: {e}"));

            let mut reader = Reader::from_str(&xml);
            let mut buf = Vec::new();
            loop {
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Eof) => break,
                    Ok(_) => buf.clear(),
                    Err(err) => panic!("invalid XML in {name}: {err}"),
                }
            }
        }
    }
}

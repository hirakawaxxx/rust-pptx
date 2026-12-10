use std::io::{Cursor, Write};

use anyhow::{Context, Result};
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::svg::{ChartSpec, ChartType};

pub const NS_CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub const NS_SPREADSHEETML: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub const REL_CHART: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
pub const REL_PACKAGE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
pub const REL_WORKSHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";

const DEFAULT_PALETTE: &[&str] = &[
    "2563EB", "F97316", "10B981", "8B5CF6", "EF4444", "06B6D4", "EAB308", "EC4899",
];

/// Native chart artifacts to embed into the PPTX archive.
#[derive(Debug, Clone)]
pub struct EmbeddedChart {
    pub rel_id: String,
    pub chart_index: usize,
    pub chart_xml: Vec<u8>,
    pub xlsx_bytes: Vec<u8>,
}

/// Builds `ppt/charts/chart{N}.xml` and its backing `Microsoft_Excel_Worksheet{N}.xlsx`.
pub fn build_chart_assets(
    spec: &ChartSpec,
    rel_id: String,
    chart_index: usize,
) -> Result<EmbeddedChart> {
    let chart_xml = build_chart_xml(spec)?;
    let xlsx_bytes = build_minimal_xlsx(spec)?;
    Ok(EmbeddedChart {
        rel_id,
        chart_index,
        chart_xml,
        xlsx_bytes,
    })
}

pub fn chart_rels_xml(chart_index: usize) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;
    let mut rels = BytesStart::new("Relationships");
    rels.push_attribute((
        "xmlns",
        "http://schemas.openxmlformats.org/package/2006/relationships",
    ));
    writer.write_event(Event::Start(rels))?;

    let target = format!("../embeddings/Microsoft_Excel_Worksheet{chart_index}.xlsx");
    let mut rel = BytesStart::new("Relationship");
    rel.push_attribute(("Id", "rId1"));
    rel.push_attribute(("Type", REL_PACKAGE));
    rel.push_attribute(("Target", target.as_str()));
    writer.write_event(Event::Empty(rel))?;

    writer.write_event(Event::End(BytesEnd::new("Relationships")))?;
    Ok(writer.into_inner().into_inner())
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

fn col_letter(mut col_zero_based: usize) -> String {
    let mut chars = Vec::new();
    loop {
        let rem = col_zero_based % 26;
        chars.push((b'A' + rem as u8) as char);
        if col_zero_based < 26 {
            break;
        }
        col_zero_based = col_zero_based / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

fn write_val_attr_el(writer: &mut Writer<Cursor<Vec<u8>>>, tag: &str, val: &str) -> Result<()> {
    let mut el = BytesStart::new(tag);
    el.push_attribute(("val", val));
    writer.write_event(Event::Empty(el))?;
    Ok(())
}

fn write_text_el(writer: &mut Writer<Cursor<Vec<u8>>>, tag: &str, text: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new(tag)))?;
    writer.write_event(Event::Text(BytesText::new(text)))?;
    writer.write_event(Event::End(BytesEnd::new(tag)))?;
    Ok(())
}

fn build_chart_xml(spec: &ChartSpec) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut root = BytesStart::new("c:chartSpace");
    root.push_attribute(("xmlns:c", NS_CHART));
    root.push_attribute(("xmlns:a", super::NS_DRAWINGML));
    root.push_attribute(("xmlns:r", super::NS_DOC_RELS));
    writer.write_event(Event::Start(root))?;

    write_val_attr_el(&mut writer, "c:date1904", "0")?;
    write_val_attr_el(&mut writer, "c:lang", "ja-JP")?;
    write_val_attr_el(&mut writer, "c:roundedCorners", "0")?;

    writer.write_event(Event::Start(BytesStart::new("c:chart")))?;

    if let Some(title) = spec
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        write_chart_title(&mut writer, title)?;
        write_val_attr_el(&mut writer, "c:autoTitleDeleted", "0")?;
    } else {
        write_val_attr_el(&mut writer, "c:autoTitleDeleted", "1")?;
    }

    writer.write_event(Event::Start(BytesStart::new("c:plotArea")))?;
    writer.write_event(Event::Empty(BytesStart::new("c:layout")))?;

    match spec.chart_type {
        ChartType::Column | ChartType::Bar => {
            let is_col = spec.chart_type == ChartType::Column;
            writer.write_event(Event::Start(BytesStart::new("c:barChart")))?;
            write_val_attr_el(&mut writer, "c:barDir", if is_col { "col" } else { "bar" })?;
            write_val_attr_el(&mut writer, "c:grouping", "clustered")?;
            write_val_attr_el(&mut writer, "c:varyColors", "0")?;

            for (idx, series) in spec.series.iter().enumerate() {
                let hex = series
                    .color
                    .as_deref()
                    .unwrap_or(DEFAULT_PALETTE[idx % DEFAULT_PALETTE.len()]);
                write_series(
                    &mut writer,
                    idx,
                    series.name.as_str(),
                    &spec.categories,
                    &series.values,
                    hex,
                    spec.chart_type,
                )?;
            }

            write_default_dlbls(&mut writer, false)?;
            write_val_attr_el(&mut writer, "c:gapWidth", "150")?;
            write_val_attr_el(&mut writer, "c:axId", "100001")?;
            write_val_attr_el(&mut writer, "c:axId", "100002")?;
            writer.write_event(Event::End(BytesEnd::new("c:barChart")))?;

            write_cat_ax(&mut writer, if is_col { "b" } else { "l" })?;
            write_val_ax(&mut writer, if is_col { "l" } else { "b" })?;
        }
        ChartType::Line => {
            writer.write_event(Event::Start(BytesStart::new("c:lineChart")))?;
            write_val_attr_el(&mut writer, "c:grouping", "standard")?;
            write_val_attr_el(&mut writer, "c:varyColors", "0")?;

            for (idx, series) in spec.series.iter().enumerate() {
                let hex = series
                    .color
                    .as_deref()
                    .unwrap_or(DEFAULT_PALETTE[idx % DEFAULT_PALETTE.len()]);
                write_series(
                    &mut writer,
                    idx,
                    series.name.as_str(),
                    &spec.categories,
                    &series.values,
                    hex,
                    ChartType::Line,
                )?;
            }

            write_default_dlbls(&mut writer, false)?;
            write_val_attr_el(&mut writer, "c:marker", "1")?;
            write_val_attr_el(&mut writer, "c:smooth", "0")?;
            write_val_attr_el(&mut writer, "c:axId", "100001")?;
            write_val_attr_el(&mut writer, "c:axId", "100002")?;
            writer.write_event(Event::End(BytesEnd::new("c:lineChart")))?;

            write_cat_ax(&mut writer, "b")?;
            write_val_ax(&mut writer, "l")?;
        }
        ChartType::Pie => {
            writer.write_event(Event::Start(BytesStart::new("c:pieChart")))?;
            write_val_attr_el(&mut writer, "c:varyColors", "1")?;
            let series = &spec.series[0];
            let hex = series.color.as_deref().unwrap_or(DEFAULT_PALETTE[0]);
            write_series(
                &mut writer,
                0,
                series.name.as_str(),
                &spec.categories,
                &series.values,
                hex,
                ChartType::Pie,
            )?;
            write_default_dlbls(&mut writer, true)?;
            write_val_attr_el(&mut writer, "c:firstSliceAng", "0")?;
            writer.write_event(Event::End(BytesEnd::new("c:pieChart")))?;
        }
    }

    write_transparent_sp_pr(&mut writer)?;
    writer.write_event(Event::End(BytesEnd::new("c:plotArea")))?;

    writer.write_event(Event::Start(BytesStart::new("c:legend")))?;
    write_val_attr_el(&mut writer, "c:legendPos", "b")?;
    write_val_attr_el(&mut writer, "c:overlay", "0")?;
    writer.write_event(Event::End(BytesEnd::new("c:legend")))?;

    write_val_attr_el(&mut writer, "c:plotVisOnly", "1")?;
    write_val_attr_el(&mut writer, "c:dispBlanksAs", "gap")?;
    writer.write_event(Event::End(BytesEnd::new("c:chart")))?;

    write_transparent_sp_pr(&mut writer)?;
    write_chart_tx_pr(&mut writer, "334155")?;

    let mut ext_data = BytesStart::new("c:externalData");
    ext_data.push_attribute(("r:id", "rId1"));
    writer.write_event(Event::Start(ext_data))?;
    write_val_attr_el(&mut writer, "c:autoUpdate", "0")?;
    writer.write_event(Event::End(BytesEnd::new("c:externalData")))?;

    writer.write_event(Event::End(BytesEnd::new("c:chartSpace")))?;
    Ok(writer.into_inner().into_inner())
}

fn write_chart_title(writer: &mut Writer<Cursor<Vec<u8>>>, title: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:title")))?;
    writer.write_event(Event::Start(BytesStart::new("c:tx")))?;
    writer.write_event(Event::Start(BytesStart::new("c:rich")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:bodyPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:lstStyle")))?;
    writer.write_event(Event::Start(BytesStart::new("a:p")))?;
    writer.write_event(Event::Start(BytesStart::new("a:r")))?;
    let mut rpr = BytesStart::new("a:rPr");
    rpr.push_attribute(("lang", "ja-JP"));
    rpr.push_attribute(("sz", "1400"));
    rpr.push_attribute(("b", "1"));
    writer.write_event(Event::Start(rpr))?;
    write_solid_fill(writer, "1E293B")?;
    writer.write_event(Event::End(BytesEnd::new("a:rPr")))?;
    write_text_el(writer, "a:t", title)?;
    writer.write_event(Event::End(BytesEnd::new("a:r")))?;
    writer.write_event(Event::End(BytesEnd::new("a:p")))?;
    writer.write_event(Event::End(BytesEnd::new("c:rich")))?;
    writer.write_event(Event::End(BytesEnd::new("c:tx")))?;
    write_val_attr_el(writer, "c:overlay", "0")?;
    writer.write_event(Event::End(BytesEnd::new("c:title")))?;
    Ok(())
}

fn write_series(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    idx: usize,
    name: &str,
    categories: &[String],
    values: &[f64],
    hex_color: &str,
    chart_type: ChartType,
) -> Result<()> {
    let idx_str = idx.to_string();
    let col = col_letter(idx + 1);
    let last_row = categories.len() + 1;

    writer.write_event(Event::Start(BytesStart::new("c:ser")))?;
    write_val_attr_el(writer, "c:idx", &idx_str)?;
    write_val_attr_el(writer, "c:order", &idx_str)?;

    // Series name reference
    writer.write_event(Event::Start(BytesStart::new("c:tx")))?;
    writer.write_event(Event::Start(BytesStart::new("c:strRef")))?;
    write_text_el(writer, "c:f", &format!("Sheet1!${col}$1"))?;
    writer.write_event(Event::Start(BytesStart::new("c:strCache")))?;
    write_val_attr_el(writer, "c:ptCount", "1")?;
    let mut pt0 = BytesStart::new("c:pt");
    pt0.push_attribute(("idx", "0"));
    writer.write_event(Event::Start(pt0))?;
    write_text_el(writer, "c:v", name)?;
    writer.write_event(Event::End(BytesEnd::new("c:pt")))?;
    writer.write_event(Event::End(BytesEnd::new("c:strCache")))?;
    writer.write_event(Event::End(BytesEnd::new("c:strRef")))?;
    writer.write_event(Event::End(BytesEnd::new("c:tx")))?;

    match chart_type {
        ChartType::Column | ChartType::Bar => {
            writer.write_event(Event::Start(BytesStart::new("c:spPr")))?;
            write_solid_fill(writer, hex_color)?;
            writer.write_event(Event::Start(BytesStart::new("a:ln")))?;
            writer.write_event(Event::Empty(BytesStart::new("a:noFill")))?;
            writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
            writer.write_event(Event::End(BytesEnd::new("c:spPr")))?;
            write_val_attr_el(writer, "c:invertIfNegative", "0")?;
        }
        ChartType::Line => {
            writer.write_event(Event::Start(BytesStart::new("c:spPr")))?;
            let mut ln = BytesStart::new("a:ln");
            ln.push_attribute(("w", "28575"));
            writer.write_event(Event::Start(ln))?;
            write_solid_fill(writer, hex_color)?;
            writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
            writer.write_event(Event::End(BytesEnd::new("c:spPr")))?;
            writer.write_event(Event::Start(BytesStart::new("c:marker")))?;
            write_val_attr_el(writer, "c:symbol", "circle")?;
            write_val_attr_el(writer, "c:size", "5")?;
            writer.write_event(Event::End(BytesEnd::new("c:marker")))?;
        }
        ChartType::Pie => {
            for i in 0..categories.len() {
                let slice_hex = DEFAULT_PALETTE[i % DEFAULT_PALETTE.len()];
                writer.write_event(Event::Start(BytesStart::new("c:dPt")))?;
                write_val_attr_el(writer, "c:idx", &i.to_string())?;
                writer.write_event(Event::Start(BytesStart::new("c:spPr")))?;
                write_solid_fill(writer, slice_hex)?;
                writer.write_event(Event::End(BytesEnd::new("c:spPr")))?;
                writer.write_event(Event::End(BytesEnd::new("c:dPt")))?;
            }
        }
    }

    // Categories
    writer.write_event(Event::Start(BytesStart::new("c:cat")))?;
    writer.write_event(Event::Start(BytesStart::new("c:strRef")))?;
    write_text_el(writer, "c:f", &format!("Sheet1!$A$2:$A${last_row}"))?;
    writer.write_event(Event::Start(BytesStart::new("c:strCache")))?;
    write_val_attr_el(writer, "c:ptCount", &categories.len().to_string())?;
    for (i, cat) in categories.iter().enumerate() {
        let mut pt = BytesStart::new("c:pt");
        pt.push_attribute(("idx", i.to_string().as_str()));
        writer.write_event(Event::Start(pt))?;
        write_text_el(writer, "c:v", cat)?;
        writer.write_event(Event::End(BytesEnd::new("c:pt")))?;
    }
    writer.write_event(Event::End(BytesEnd::new("c:strCache")))?;
    writer.write_event(Event::End(BytesEnd::new("c:strRef")))?;
    writer.write_event(Event::End(BytesEnd::new("c:cat")))?;

    // Values
    writer.write_event(Event::Start(BytesStart::new("c:val")))?;
    writer.write_event(Event::Start(BytesStart::new("c:numRef")))?;
    write_text_el(writer, "c:f", &format!("Sheet1!${col}$2:${col}${last_row}"))?;
    writer.write_event(Event::Start(BytesStart::new("c:numCache")))?;
    write_text_el(writer, "c:formatCode", "General")?;
    write_val_attr_el(writer, "c:ptCount", &values.len().to_string())?;
    for (i, val) in values.iter().enumerate() {
        let mut pt = BytesStart::new("c:pt");
        pt.push_attribute(("idx", i.to_string().as_str()));
        writer.write_event(Event::Start(pt))?;
        write_text_el(writer, "c:v", &val.to_string())?;
        writer.write_event(Event::End(BytesEnd::new("c:pt")))?;
    }
    writer.write_event(Event::End(BytesEnd::new("c:numCache")))?;
    writer.write_event(Event::End(BytesEnd::new("c:numRef")))?;
    writer.write_event(Event::End(BytesEnd::new("c:val")))?;

    if chart_type == ChartType::Line {
        write_val_attr_el(writer, "c:smooth", "0")?;
    }

    writer.write_event(Event::End(BytesEnd::new("c:ser")))?;
    Ok(())
}

fn write_transparent_sp_pr(writer: &mut Writer<Cursor<Vec<u8>>>) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:spPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:noFill")))?;
    writer.write_event(Event::Start(BytesStart::new("a:ln")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:noFill")))?;
    writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
    writer.write_event(Event::End(BytesEnd::new("c:spPr")))?;
    Ok(())
}

fn write_chart_tx_pr(writer: &mut Writer<Cursor<Vec<u8>>>, hex: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:txPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:bodyPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:lstStyle")))?;
    writer.write_event(Event::Start(BytesStart::new("a:p")))?;
    writer.write_event(Event::Start(BytesStart::new("a:pPr")))?;
    let mut def_rpr = BytesStart::new("a:defRPr");
    def_rpr.push_attribute(("sz", "1000"));
    writer.write_event(Event::Start(def_rpr))?;
    write_solid_fill(writer, hex)?;
    writer.write_event(Event::End(BytesEnd::new("a:defRPr")))?;
    writer.write_event(Event::End(BytesEnd::new("a:pPr")))?;
    let mut end_rpr = BytesStart::new("a:endParaRPr");
    end_rpr.push_attribute(("lang", "ja-JP"));
    writer.write_event(Event::Empty(end_rpr))?;
    writer.write_event(Event::End(BytesEnd::new("a:p")))?;
    writer.write_event(Event::End(BytesEnd::new("c:txPr")))?;
    Ok(())
}

fn write_solid_fill(writer: &mut Writer<Cursor<Vec<u8>>>, hex: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("a:solidFill")))?;
    let mut clr = BytesStart::new("a:srgbClr");
    clr.push_attribute(("val", hex));
    writer.write_event(Event::Empty(clr))?;
    writer.write_event(Event::End(BytesEnd::new("a:solidFill")))?;
    Ok(())
}

fn write_default_dlbls(writer: &mut Writer<Cursor<Vec<u8>>>, pie: bool) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:dLbls")))?;
    write_val_attr_el(writer, "c:showLegendKey", "0")?;
    write_val_attr_el(writer, "c:showVal", "0")?;
    write_val_attr_el(writer, "c:showCatName", if pie { "1" } else { "0" })?;
    write_val_attr_el(writer, "c:showSerName", "0")?;
    write_val_attr_el(writer, "c:showPercent", if pie { "1" } else { "0" })?;
    write_val_attr_el(writer, "c:showBubbleSize", "0")?;
    if pie {
        write_val_attr_el(writer, "c:showLeaderLines", "1")?;
    }
    writer.write_event(Event::End(BytesEnd::new("c:dLbls")))?;
    Ok(())
}

fn write_cat_ax(writer: &mut Writer<Cursor<Vec<u8>>>, ax_pos: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:catAx")))?;
    write_val_attr_el(writer, "c:axId", "100001")?;
    writer.write_event(Event::Start(BytesStart::new("c:scaling")))?;
    write_val_attr_el(writer, "c:orientation", "minMax")?;
    writer.write_event(Event::End(BytesEnd::new("c:scaling")))?;
    write_val_attr_el(writer, "c:delete", "0")?;
    write_val_attr_el(writer, "c:axPos", ax_pos)?;
    write_val_attr_el(writer, "c:majorTickMark", "out")?;
    write_val_attr_el(writer, "c:minorTickMark", "none")?;
    write_val_attr_el(writer, "c:tickLblPos", "nextTo")?;
    write_val_attr_el(writer, "c:crossAx", "100002")?;
    write_val_attr_el(writer, "c:crosses", "autoZero")?;
    write_val_attr_el(writer, "c:auto", "1")?;
    write_val_attr_el(writer, "c:lblAlgn", "ctr")?;
    write_val_attr_el(writer, "c:lblOffset", "100")?;
    writer.write_event(Event::End(BytesEnd::new("c:catAx")))?;
    Ok(())
}

fn write_val_ax(writer: &mut Writer<Cursor<Vec<u8>>>, ax_pos: &str) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("c:valAx")))?;
    write_val_attr_el(writer, "c:axId", "100002")?;
    writer.write_event(Event::Start(BytesStart::new("c:scaling")))?;
    write_val_attr_el(writer, "c:orientation", "minMax")?;
    writer.write_event(Event::End(BytesEnd::new("c:scaling")))?;
    write_val_attr_el(writer, "c:delete", "0")?;
    write_val_attr_el(writer, "c:axPos", ax_pos)?;
    writer.write_event(Event::Empty(BytesStart::new("c:majorGridlines")))?;
    let mut num_fmt = BytesStart::new("c:numFmt");
    num_fmt.push_attribute(("formatCode", "General"));
    num_fmt.push_attribute(("sourceLinked", "1"));
    writer.write_event(Event::Empty(num_fmt))?;
    write_val_attr_el(writer, "c:majorTickMark", "out")?;
    write_val_attr_el(writer, "c:minorTickMark", "none")?;
    write_val_attr_el(writer, "c:tickLblPos", "nextTo")?;
    write_val_attr_el(writer, "c:crossAx", "100001")?;
    write_val_attr_el(writer, "c:crosses", "autoZero")?;
    write_val_attr_el(writer, "c:crossBetween", "between")?;
    writer.write_event(Event::End(BytesEnd::new("c:valAx")))?;
    Ok(())
}

fn build_minimal_xlsx(spec: &ChartSpec) -> Result<Vec<u8>> {
    let sheet_xml = build_sheet1_xml(spec)?;
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let workbook = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="{NS_SPREADSHEETML}" xmlns:r="{}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        super::NS_DOC_RELS
    );
    let workbook_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL_WORKSHEET}" Target="worksheets/sheet1.xml"/></Relationships>"#
    );

    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (path, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_xml.as_slice()),
    ] {
        zip.start_file(path, options)
            .with_context(|| format!("failed to start xlsx entry {path}"))?;
        zip.write_all(bytes)
            .with_context(|| format!("failed to write xlsx entry {path}"))?;
    }

    let cursor = zip
        .finish()
        .context("failed to finalize embedded xlsx archive")?;
    Ok(cursor.into_inner())
}

fn build_sheet1_xml(spec: &ChartSpec) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;
    let mut ws = BytesStart::new("worksheet");
    ws.push_attribute(("xmlns", NS_SPREADSHEETML));
    writer.write_event(Event::Start(ws))?;
    writer.write_event(Event::Start(BytesStart::new("sheetData")))?;

    // Header row (Row 1): B1, C1, ... = series names
    let mut row1 = BytesStart::new("row");
    row1.push_attribute(("r", "1"));
    writer.write_event(Event::Start(row1))?;
    for (idx, series) in spec.series.iter().enumerate() {
        let cell_ref = format!("{}1", col_letter(idx + 1));
        write_inline_str_cell(&mut writer, &cell_ref, &series.name)?;
    }
    writer.write_event(Event::End(BytesEnd::new("row")))?;

    // Data rows (Row 2..): A{r} = category, B{r}.. = values
    for (cat_idx, cat) in spec.categories.iter().enumerate() {
        let row_num = cat_idx + 2;
        let row_num_str = row_num.to_string();
        let mut row = BytesStart::new("row");
        row.push_attribute(("r", row_num_str.as_str()));
        writer.write_event(Event::Start(row))?;

        write_inline_str_cell(&mut writer, &format!("A{row_num}"), cat)?;
        for (ser_idx, series) in spec.series.iter().enumerate() {
            let cell_ref = format!("{}{row_num}", col_letter(ser_idx + 1));
            let mut c = BytesStart::new("c");
            c.push_attribute(("r", cell_ref.as_str()));
            writer.write_event(Event::Start(c))?;
            write_text_el(&mut writer, "v", &series.values[cat_idx].to_string())?;
            writer.write_event(Event::End(BytesEnd::new("c")))?;
        }
        writer.write_event(Event::End(BytesEnd::new("row")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("sheetData")))?;
    writer.write_event(Event::End(BytesEnd::new("worksheet")))?;
    Ok(writer.into_inner().into_inner())
}

fn write_inline_str_cell(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    cell_ref: &str,
    value: &str,
) -> Result<()> {
    let mut c = BytesStart::new("c");
    c.push_attribute(("r", cell_ref));
    c.push_attribute(("t", "inlineStr"));
    writer.write_event(Event::Start(c))?;
    writer.write_event(Event::Start(BytesStart::new("is")))?;
    write_text_el(writer, "t", value)?;
    writer.write_event(Event::End(BytesEnd::new("is")))?;
    writer.write_event(Event::End(BytesEnd::new("c")))?;
    Ok(())
}

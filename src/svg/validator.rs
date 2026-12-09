use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};

use crate::store::ValidationStatus;

/// Elements allowed by the MVP `ppt-master` SVG contract.
/// Any element outside this list is rejected (fail-closed).
pub const ALLOWED_ELEMENTS: &[&str] = &[
    "svg",
    "defs",
    "g",
    "a",
    "title",
    "desc",
    "rect",
    "circle",
    "ellipse",
    "line",
    "path",
    "polygon",
    "polyline",
    "text",
    "tspan",
    "image",
    "linearGradient",
    "radialGradient",
    "stop",
    "use",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewBox {
    pub min_x: f64,
    pub min_y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationError {
    pub code: String,
    pub message: String,
    pub element: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub view_box: Option<ViewBox>,
    pub errors: Vec<ValidationError>,
}

impl ValidationReport {
    pub fn status(&self) -> ValidationStatus {
        if self.valid {
            ValidationStatus::Valid
        } else {
            ValidationStatus::Invalid
        }
    }
}

/// Validates an SVG document against the MVP `ppt-master` contract using a fail-closed policy.
pub fn validate_svg(svg: &str) -> ValidationReport {
    let mut errors = Vec::new();
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);

    let mut buf = Vec::new();
    let mut saw_root = false;
    let mut view_box: Option<ViewBox> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let raw_name = e.name().as_ref().to_string();
                let local_name = local_element_name(&raw_name);

                if !saw_root {
                    saw_root = true;
                    if local_name != "svg" {
                        errors.push(ValidationError {
                            code: "invalid_root_element".to_string(),
                            message: format!("root element must be <svg>, found <{raw_name}>"),
                            element: Some(raw_name.clone()),
                        });
                    } else {
                        view_box = inspect_root_viewbox(e, &mut errors);
                    }
                } else if !ALLOWED_ELEMENTS.contains(&local_name) {
                    errors.push(ValidationError {
                        code: "disallowed_element".to_string(),
                        message: format!(
                            "element <{raw_name}> is not allowed by the MVP ppt-master SVG contract"
                        ),
                        element: Some(raw_name.clone()),
                    });
                }

                inspect_attributes(e, &raw_name, &mut errors);
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => {
                errors.push(ValidationError {
                    code: "xml_parse_error".to_string(),
                    message: format!("malformed XML: {err}"),
                    element: None,
                });
                break;
            }
        }
        buf.clear();
    }

    if !saw_root && errors.is_empty() {
        errors.push(ValidationError {
            code: "empty_document".to_string(),
            message: "SVG document has no root element".to_string(),
            element: None,
        });
    }

    if errors.is_empty()
        && let Err(err) = super::parse_svg(svg)
    {
        errors.push(ValidationError {
            code: "usvg_parse_error".to_string(),
            message: format!("failed to parse SVG with usvg: {err}"),
            element: None,
        });
    }

    ValidationReport {
        valid: errors.is_empty(),
        view_box,
        errors,
    }
}

fn local_element_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn inspect_root_viewbox(e: &BytesStart<'_>, errors: &mut Vec<ValidationError>) -> Option<ViewBox> {
    let mut raw_viewbox: Option<String> = None;

    for attr_res in e.attributes() {
        let Ok(attr) = attr_res else {
            continue;
        };
        if attr.key.as_ref() == "viewBox"
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
        {
            raw_viewbox = Some(val.into_owned());
        }
    }

    let Some(raw) = raw_viewbox else {
        errors.push(ValidationError {
            code: "missing_viewbox".to_string(),
            message: "root <svg> element must specify a valid viewBox attribute".to_string(),
            element: Some("svg".to_string()),
        });
        return None;
    };

    match parse_viewbox(&raw) {
        Some(vb) => Some(vb),
        None => {
            errors.push(ValidationError {
                code: "invalid_viewbox".to_string(),
                message: format!(
                    "invalid viewBox '{raw}': expected 4 finite numbers with width > 0 and height > 0"
                ),
                element: Some("svg".to_string()),
            });
            None
        }
    }
}

fn parse_viewbox(raw: &str) -> Option<ViewBox> {
    let nums: Vec<f64> = raw
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;

    if nums.len() != 4 || !nums.iter().all(|n| n.is_finite()) {
        return None;
    }

    let (min_x, min_y, width, height) = (nums[0], nums[1], nums[2], nums[3]);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    Some(ViewBox {
        min_x,
        min_y,
        width,
        height,
    })
}

fn inspect_attributes(e: &BytesStart<'_>, element_name: &str, errors: &mut Vec<ValidationError>) {
    for attr_res in e.attributes() {
        let attr = match attr_res {
            Ok(a) => a,
            Err(err) => {
                errors.push(ValidationError {
                    code: "xml_attribute_error".to_string(),
                    message: format!("invalid attribute on <{element_name}>: {err}"),
                    element: Some(element_name.to_string()),
                });
                continue;
            }
        };

        let key = attr.key.as_ref();
        let lower_key = key.to_ascii_lowercase();

        if lower_key.starts_with("on") && lower_key.len() > 2 {
            errors.push(ValidationError {
                code: "disallowed_attribute".to_string(),
                message: format!("event handler attribute '{key}' is not allowed"),
                element: Some(element_name.to_string()),
            });
            continue;
        }

        if (lower_key == "href" || lower_key == "xlink:href")
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
            && val.trim().to_ascii_lowercase().starts_with("javascript:")
        {
            errors.push(ValidationError {
                code: "disallowed_attribute".to_string(),
                message: format!("javascript: URI in '{key}' is not allowed"),
                element: Some(element_name.to_string()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_mvp_svg() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="0%">
                  <stop offset="0%" stop-color="#1E3A8A"/>
                  <stop offset="100%" stop-color="#2563EB"/>
                </linearGradient>
              </defs>
              <rect x="0" y="0" width="1280" height="720" fill="url(#bg)"/>
              <g>
                <circle cx="100" cy="100" r="40" fill="#FFFFFF"/>
                <text x="200" y="120" font-size="36" fill="#FFFFFF">
                  <tspan>Hello Slide</tspan>
                </text>
              </g>
            </svg>
        "##;

        let report = validate_svg(svg);
        assert!(report.valid, "unexpected errors: {:?}", report.errors);
        assert_eq!(report.status(), ValidationStatus::Valid);
        assert_eq!(
            report.view_box,
            Some(ViewBox {
                min_x: 0.0,
                min_y: 0.0,
                width: 1280.0,
                height: 720.0,
            })
        );
    }

    #[test]
    fn rejects_disallowed_elements_fail_closed() {
        let svg = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <foreignObject x="0" y="0" width="100" height="100"/>
              <script>alert(1)</script>
              <filter id="f1"><feGaussianBlur stdDeviation="5"/></filter>
            </svg>
        "#;

        let report = validate_svg(svg);
        assert!(!report.valid);
        assert_eq!(report.status(), ValidationStatus::Invalid);

        let rejected: Vec<&str> = report
            .errors
            .iter()
            .filter(|e| e.code == "disallowed_element")
            .filter_map(|e| e.element.as_deref())
            .collect();
        assert_eq!(
            rejected,
            vec!["foreignObject", "script", "filter", "feGaussianBlur"]
        );
    }

    #[test]
    fn rejects_missing_or_invalid_viewbox() {
        let missing =
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;
        let report = validate_svg(missing);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "missing_viewbox"));

        let invalid = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 0 720"><rect width="10" height="10"/></svg>"#;
        let report = validate_svg(invalid);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "invalid_viewbox"));
    }

    #[test]
    fn rejects_non_svg_root_and_event_attributes() {
        let non_svg = r#"<html><body>nope</body></html>"#;
        let report = validate_svg(non_svg);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "invalid_root_element")
        );

        let with_event = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <a href="javascript:alert(1)">
                <rect width="100" height="100" onclick="alert(1)"/>
              </a>
            </svg>
        "#;
        let report = validate_svg(with_event);
        assert!(!report.valid);
        assert_eq!(
            report
                .errors
                .iter()
                .filter(|e| e.code == "disallowed_attribute")
                .count(),
            2
        );
    }

    #[test]
    fn rejects_malformed_xml() {
        let broken = r#"<svg viewBox="0 0 1280 720"><rect></svg>"#;
        let report = validate_svg(broken);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "xml_parse_error"));
    }

    #[test]
    fn rejects_unsupported_clip_path_fail_closed() {
        let svg = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs><clipPath id="c"><rect width="100" height="100"/></clipPath></defs>
              <rect width="100" height="100"/>
            </svg>
        "#;
        let report = validate_svg(svg);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "disallowed_element" && e.element.as_deref() == Some("clipPath"))
        );
    }
}

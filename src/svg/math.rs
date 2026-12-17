//! LaTeX → Office Math (OMML) for `data-pptx-inline-formula` runs and
//! `<g data-pptx-replace-with="formula">` blocks.
//!
//! A fail-closed subset of the Microsoft 365 LaTeX profile: fractions, roots,
//! scripts, n-ary operators, functions and limits, `\left…\right` delimiters,
//! accents, bars, text/font commands, matrices, `cases` and `aligned`. An unknown
//! command is an error, so raw LaTeX never reaches a slide.

use std::fmt::Write as _;

use quick_xml::escape::escape;
use roxmltree::Node;
use serde::Deserialize;

use super::chart::{ChartBounds, normalize_hex_color};

pub const NS_MATH: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

/// Symbols that compile to one character run (`\alpha` → `α`).
#[rustfmt::skip]
const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ϵ"),
    ("varepsilon", "ε"), ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("vartheta", "ϑ"),
    ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"),
    ("pi", "π"), ("varpi", "ϖ"), ("rho", "ρ"), ("varrho", "ϱ"), ("sigma", "σ"),
    ("varsigma", "ς"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "ϕ"), ("varphi", "φ"),
    ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"),
    ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Upsilon", "Υ"), ("Phi", "Φ"),
    ("Psi", "Ψ"), ("Omega", "Ω"), ("infty", "∞"), ("pm", "±"), ("mp", "∓"), ("times", "×"),
    ("div", "÷"), ("cdot", "⋅"), ("ast", "∗"), ("star", "⋆"), ("circ", "∘"), ("bullet", "∙"),
    ("leq", "≤"), ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"),
    ("approx", "≈"), ("equiv", "≡"), ("sim", "∼"), ("simeq", "≃"), ("cong", "≅"),
    ("propto", "∝"), ("ll", "≪"), ("gg", "≫"), ("to", "→"), ("rightarrow", "→"),
    ("leftarrow", "←"), ("leftrightarrow", "↔"), ("Rightarrow", "⇒"), ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"), ("mapsto", "↦"), ("implies", "⟹"), ("iff", "⟺"), ("uparrow", "↑"),
    ("downarrow", "↓"), ("in", "∈"), ("notin", "∉"), ("ni", "∋"), ("subset", "⊂"),
    ("subseteq", "⊆"), ("supset", "⊃"), ("supseteq", "⊇"), ("cup", "∪"), ("cap", "∩"),
    ("setminus", "∖"), ("emptyset", "∅"), ("varnothing", "∅"), ("forall", "∀"), ("exists", "∃"),
    ("neg", "¬"), ("lnot", "¬"), ("land", "∧"), ("wedge", "∧"), ("lor", "∨"), ("vee", "∨"),
    ("oplus", "⊕"), ("otimes", "⊗"), ("perp", "⊥"), ("parallel", "∥"), ("mid", "∣"),
    ("partial", "∂"), ("nabla", "∇"), ("hbar", "ℏ"), ("ell", "ℓ"), ("Re", "ℜ"), ("Im", "ℑ"),
    ("aleph", "ℵ"), ("angle", "∠"), ("triangle", "△"), ("prime", "′"), ("degree", "°"),
    ("ldots", "…"), ("dots", "…"), ("cdots", "⋯"), ("vdots", "⋮"), ("ddots", "⋱"),
    ("therefore", "∴"), ("because", "∵"), ("langle", "⟨"), ("rangle", "⟩"), ("lfloor", "⌊"),
    ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"), ("vert", "|"), ("Vert", "‖"), ("{", "{"),
    ("}", "}"), ("|", "‖"), ("%", "%"), ("$", "$"), ("#", "#"), ("&", "&"), ("_", "_"),
];

/// Spacing commands, as the space characters they compile to.
#[rustfmt::skip]
const SPACES: &[(&str, &str)] = &[
    (",", "\u{2009}"), (":", "\u{2005}"), (";", "\u{2004}"), ("!", ""), (" ", " "),
    ("quad", "\u{2003}"), ("qquad", "\u{2003}\u{2003}"),
];

/// n-ary operators: (command, character, limits under/over rather than as scripts).
#[rustfmt::skip]
const NARY: &[(&str, &str, bool)] = &[
    ("sum", "∑", true), ("prod", "∏", true), ("coprod", "∐", true), ("bigcup", "⋃", true),
    ("bigcap", "⋂", true), ("int", "∫", false), ("iint", "∬", false), ("iiint", "∭", false),
    ("oint", "∮", false),
];

#[rustfmt::skip]
const FUNCTIONS: &[&str] = &[
   
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "lg", "exp", "lim", "max", "min", "sup", "inf", "det", "gcd", "arg", "deg", "dim",
    "ker", "hom", "Pr", "liminf", "limsup",
];

#[rustfmt::skip]
const ACCENTS: &[(&str, &str)] = &[
    ("hat", "\u{0302}"), ("widehat", "\u{0302}"), ("bar", "\u{0305}"), ("vec", "\u{20D7}"),
    ("dot", "\u{0307}"), ("ddot", "\u{0308}"), ("tilde", "\u{0303}"), ("widetilde", "\u{0303}"),
    ("check", "\u{030C}"), ("breve", "\u{0306}"), ("acute", "\u{0301}"), ("grave", "\u{0300}"),
];

/// `\begin{…}` matrix environments and their delimiters.
#[rustfmt::skip]
const MATRICES: &[(&str, &str, &str)] = &[
    ("matrix", "", ""), ("pmatrix", "(", ")"), ("bmatrix", "[", "]"), ("Bmatrix", "{", "}"),
    ("vmatrix", "|", "|"), ("Vmatrix", "‖", "‖"),
];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Cmd(String),
    Open,
    Close,
    Sup,
    Sub,
    Amp,
    NewRow,
    Char(char),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('\\') => Tok::NewRow,
                Some(c) if c.is_ascii_alphabetic() => {
                    let mut name = c.to_string();
                    while let Some(&n) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
                        name.push(n);
                        chars.next();
                    }
                    Tok::Cmd(name)
                }
                Some(c) => Tok::Cmd(c.to_string()),
                None => return Err("LaTeX ends with a lone backslash".into()),
            },
            '{' => Tok::Open,
            '}' => Tok::Close,
            '^' => Tok::Sup,
            '_' => Tok::Sub,
            '&' => Tok::Amp,
            '%' => return Err("LaTeX comments (%) are not supported; write \\%".into()),
            '~' => Tok::Cmd(" ".into()),
            c => Tok::Char(c),
        });
    }
    Ok(out)
}

/// Run style: `None` = math italic default, else an OMML `m:sty` / `m:scr` property.
type Sty = Option<&'static str>;

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    /// `<a:rPr>` copied into every run and control property, carrying size/color/font.
    rpr: &'a str,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(&Tok::Char(' ')) {
            self.pos += 1;
        }
    }

    fn ctrl(&self) -> String {
        format!("<m:ctrlPr>{}</m:ctrlPr>", self.rpr)
    }

    fn run(&self, text: &str, sty: Sty) -> String {
        if text.is_empty() {
            return String::new();
        }
        let m_rpr = match sty {
            None => String::new(),
            Some(s) if s.starts_with("scr:") => {
                format!(
                    r#"<m:rPr><m:scr m:val="{}"/><m:sty m:val="p"/></m:rPr>"#,
                    &s[4..]
                )
            }
            Some(s) => format!(r#"<m:rPr><m:sty m:val="{s}"/></m:rPr>"#),
        };
        let space = if text.contains(' ') {
            r#" xml:space="preserve""#
        } else {
            ""
        };
        format!(
            "<m:r>{m_rpr}{}<m:t{space}>{}</m:t></m:r>",
            self.rpr,
            escape(text)
        )
    }

    /// `{…}` group or a single token, as OMML content.
    fn arg(&mut self) -> Result<String, String> {
        self.skip_spaces();
        match self.peek() {
            Some(Tok::Open) => {
                self.pos += 1;
                let body = self.expr(None)?;
                self.expect_close()?;
                Ok(body)
            }
            Some(_) => self.atom(None),
            None => Err("LaTeX command is missing an argument".into()),
        }
    }

    /// Raw text of a `{…}` group (for `\text`, `\begin`).
    fn raw_arg(&mut self) -> Result<String, String> {
        self.skip_spaces();
        if self.next() != Some(Tok::Open) {
            return Err("expected {".into());
        }
        let mut out = String::new();
        let mut depth = 0;
        loop {
            match self.next() {
                Some(Tok::Close) if depth == 0 => return Ok(out),
                Some(Tok::Close) => {
                    depth -= 1;
                    out.push('}');
                }
                Some(Tok::Open) => {
                    depth += 1;
                    out.push('{');
                }
                Some(Tok::Char(c)) => out.push(c),
                Some(Tok::Cmd(c)) if c.len() == 1 && !c.chars().all(char::is_alphabetic) => {
                    out.push_str(if c == " " { " " } else { &c })
                }
                Some(Tok::Cmd(c)) => return Err(format!("\\{c} is not allowed inside text")),
                Some(Tok::Sup) => out.push('^'),
                Some(Tok::Sub) => out.push('_'),
                Some(Tok::Amp) | Some(Tok::NewRow) => return Err("& or \\\\ inside text".into()),
                None => return Err("unclosed {".into()),
            }
        }
    }

    fn expect_close(&mut self) -> Result<(), String> {
        match self.next() {
            Some(Tok::Close) => Ok(()),
            _ => Err("unbalanced braces in LaTeX".into()),
        }
    }

    /// Optional `^…` / `_…` after a base.
    fn scripts(&mut self) -> Result<(Option<String>, Option<String>), String> {
        let (mut sub, mut sup) = (None, None);
        loop {
            self.skip_spaces();
            match self.peek() {
                Some(Tok::Sup) if sup.is_none() => {
                    self.pos += 1;
                    sup = Some(self.arg()?);
                }
                Some(Tok::Sub) if sub.is_none() => {
                    self.pos += 1;
                    sub = Some(self.arg()?);
                }
                Some(Tok::Char('\'')) if sup.is_none() => {
                    self.pos += 1;
                    sup = Some(self.run("′", Some("p")));
                }
                Some(Tok::Sup | Tok::Sub) => return Err("double superscript or subscript".into()),
                _ => return Ok((sub, sup)),
            }
        }
    }

    fn with_scripts(&self, base: String, sub: Option<String>, sup: Option<String>) -> String {
        let c = self.ctrl();
        match (sub, sup) {
            (None, None) => base,
            (Some(b), None) => format!(
                "<m:sSub><m:sSubPr>{c}</m:sSubPr><m:e>{base}</m:e><m:sub>{b}</m:sub></m:sSub>"
            ),
            (None, Some(p)) => format!(
                "<m:sSup><m:sSupPr>{c}</m:sSupPr><m:e>{base}</m:e><m:sup>{p}</m:sup></m:sSup>"
            ),
            (Some(b), Some(p)) => format!(
                "<m:sSubSup><m:sSubSupPr>{c}</m:sSubSupPr><m:e>{base}</m:e><m:sub>{b}</m:sub><m:sup>{p}</m:sup></m:sSubSup>"
            ),
        }
    }

    /// A sequence up to `}` / end / `&` / `\\` / `\right` / `\end`.
    fn expr(&mut self, sty: Sty) -> Result<String, String> {
        let mut out = String::new();
        loop {
            self.skip_spaces();
            match self.peek() {
                None | Some(Tok::Close | Tok::Amp | Tok::NewRow) => return Ok(out),
                Some(Tok::Cmd(c)) if c == "right" || c == "end" || c == "middle" => {
                    return Ok(out);
                }
                _ => out += &self.item(sty)?,
            }
        }
    }

    /// One atom plus its scripts.
    fn item(&mut self, sty: Sty) -> Result<String, String> {
        if let Some(Tok::Sup | Tok::Sub) = self.peek() {
            let (sub, sup) = self.scripts()?;
            return Ok(self.with_scripts(String::new(), sub, sup));
        }
        if let Some(Tok::Cmd(name)) = self.peek().cloned() {
            if let Some(&(_, chr, under)) = NARY.iter().find(|n| n.0 == name) {
                self.pos += 1;
                return self.nary(chr, under, sty);
            }
            if FUNCTIONS.contains(&name.as_str()) {
                self.pos += 1;
                return self.func(&name, sty);
            }
            if name == "operatorname" {
                self.pos += 1;
                let fname = self.raw_arg()?;
                return self.func(&fname, sty);
            }
        }
        let base = self.atom(sty)?;
        let (sub, sup) = self.scripts()?;
        Ok(self.with_scripts(base, sub, sup))
    }

    fn nary(&mut self, chr: &str, under: bool, sty: Sty) -> Result<String, String> {
        let (sub, sup) = self.scripts()?;
        self.skip_spaces();
        let body = match self.peek() {
            None | Some(Tok::Close | Tok::Amp | Tok::NewRow) => String::new(),
            _ => self.item(sty)?,
        };
        Ok(format!(
            r#"<m:nary><m:naryPr><m:chr m:val="{chr}"/><m:limLoc m:val="{}"/>{}{}{}</m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{body}</m:e></m:nary>"#,
            if under { "undOvr" } else { "subSup" },
            if sub.is_none() {
                r#"<m:subHide m:val="1"/>"#
            } else {
                ""
            },
            if sup.is_none() {
                r#"<m:supHide m:val="1"/>"#
            } else {
                ""
            },
            self.ctrl(),
            sub.unwrap_or_default(),
            sup.unwrap_or_default(),
        ))
    }

    fn func(&mut self, name: &str, sty: Sty) -> Result<String, String> {
        let (sub, sup) = self.scripts()?;
        let c = self.ctrl();
        let fname = self.run(name, Some("p"));
        // Limits sit under the name (lim, max, …); other scripts attach to it.
        let fname = match (sub, sup) {
            (Some(lim), None) => format!(
                "<m:limLow><m:limLowPr>{c}</m:limLowPr><m:e>{fname}</m:e><m:lim>{lim}</m:lim></m:limLow>"
            ),
            (sub, sup) => self.with_scripts(fname, sub, sup),
        };
        self.skip_spaces();
        let body = match self.peek() {
            None | Some(Tok::Close | Tok::Amp | Tok::NewRow) => String::new(),
            _ => self.item(sty)?,
        };
        Ok(format!(
            "<m:func><m:funcPr>{c}</m:funcPr><m:fName>{fname}</m:fName><m:e>{body}</m:e></m:func>"
        ))
    }

    fn delimiter(&mut self) -> Result<String, String> {
        self.skip_spaces();
        Ok(match self.next() {
            Some(Tok::Char('.')) => String::new(),
            Some(Tok::Char(c)) if "()[]|/".contains(c) => c.to_string(),
            Some(Tok::Cmd(c)) => SYMBOLS
                .iter()
                .find(|s| s.0 == c)
                .filter(|s| {
                    [
                        "{", "}", "|", "langle", "rangle", "lfloor", "rfloor", "lceil", "rceil",
                        "vert", "Vert",
                    ]
                    .contains(&s.0)
                })
                .map(|s| s.1.to_string())
                .ok_or_else(|| format!("\\{c} is not a delimiter"))?,
            _ => return Err("expected a delimiter after \\left or \\right".into()),
        })
    }

    fn delimited(&self, beg: &str, end: &str, items: &[String]) -> String {
        let mut out = format!(
            r#"<m:d><m:dPr><m:begChr m:val="{}"/>{}<m:endChr m:val="{}"/>{}</m:dPr>"#,
            escape(beg),
            if items.len() > 1 {
                r#"<m:sepChr m:val="|"/>"#
            } else {
                ""
            },
            escape(end),
            self.ctrl()
        );
        for e in items {
            let _ = write!(out, "<m:e>{e}</m:e>");
        }
        out + "</m:d>"
    }

    /// Rows of `&`-separated cells up to `\end{env}`.
    fn rows(&mut self, env: &str) -> Result<Vec<Vec<String>>, String> {
        let mut rows = vec![vec![]];
        loop {
            let cell = self.expr(None)?;
            rows.last_mut().unwrap().push(cell);
            match self.next() {
                Some(Tok::Amp) => {}
                Some(Tok::NewRow) => rows.push(vec![]),
                Some(Tok::Cmd(c)) if c == "end" => {
                    let name = self.raw_arg()?;
                    if name != env {
                        return Err(format!("\\begin{{{env}}} closed by \\end{{{name}}}"));
                    }
                    // A trailing \\ leaves one empty row.
                    if rows.len() > 1
                        && rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty())
                    {
                        rows.pop();
                    }
                    return Ok(rows);
                }
                _ => return Err(format!("unclosed \\begin{{{env}}}")),
            }
        }
    }

    fn environment(&mut self) -> Result<String, String> {
        let env = self.raw_arg()?;
        let c = self.ctrl();
        if let Some(&(_, beg, end)) = MATRICES.iter().find(|m| m.0 == env) {
            let rows = self.rows(&env)?;
            let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
            let mut m = format!(
                r#"<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val="{cols}"/><m:mcJc m:val="center"/></m:mcPr></m:mc></m:mcs>{c}</m:mPr>"#
            );
            for row in &rows {
                m.push_str("<m:mr>");
                for i in 0..cols {
                    let _ = write!(m, "<m:e>{}</m:e>", row.get(i).map_or("", String::as_str));
                }
                m.push_str("</m:mr>");
            }
            m.push_str("</m:m>");
            return Ok(if beg.is_empty() {
                m
            } else {
                self.delimited(beg, end, &[m])
            });
        }
        match env.as_str() {
            "cases" | "aligned" | "align" | "align*" | "gathered" | "split" => {
                let rows = self.rows(&env)?;
                // shortcut: `&` becomes a space, not an alignment point; use m:aln if columns must line up.
                let gap = if env == "cases" {
                    self.run("\u{2003}", Some("p"))
                } else {
                    String::new()
                };
                let mut arr = format!("<m:eqArr><m:eqArrPr>{c}</m:eqArrPr>");
                for row in rows {
                    let _ = write!(arr, "<m:e>{}</m:e>", row.join(&gap));
                }
                arr.push_str("</m:eqArr>");
                Ok(if env == "cases" {
                    self.delimited("{", "", &[arr])
                } else {
                    arr
                })
            }
            _ => Err(format!("unsupported LaTeX environment {env:?}")),
        }
    }

    fn atom(&mut self, sty: Sty) -> Result<String, String> {
        self.skip_spaces();
        let c = self.ctrl();
        match self.next() {
            Some(Tok::Open) => {
                let body = self.expr(sty)?;
                self.expect_close()?;
                Ok(body)
            }
            Some(Tok::Char(ch)) => Ok(match ch {
                '-' => self.run("−", sty),
                '*' => self.run("∗", sty),
                c if c.is_alphabetic() => self.run(&c.to_string(), sty),
                c => self.run(&c.to_string(), sty.or(Some("p"))),
            }),
            Some(Tok::Cmd(name)) => {
                if let Some(s) = SYMBOLS.iter().find(|s| s.0 == name) {
                    return Ok(self.run(s.1, sty));
                }
                if let Some(s) = SPACES.iter().find(|s| s.0 == name) {
                    return Ok(self.run(s.1, Some("p")));
                }
                if let Some(a) = ACCENTS.iter().find(|a| a.0 == name) {
                    let body = self.arg()?;
                    return Ok(format!(
                        r#"<m:acc><m:accPr><m:chr m:val="{}"/>{c}</m:accPr><m:e>{body}</m:e></m:acc>"#,
                        a.1
                    ));
                }
                match name.as_str() {
                    "frac" | "dfrac" | "tfrac" | "binom" => {
                        let num = self.arg()?;
                        let den = self.arg()?;
                        if name == "binom" {
                            let f = format!(
                                r#"<m:f><m:fPr><m:type m:val="noBar"/>{c}</m:fPr><m:num>{num}</m:num><m:den>{den}</m:den></m:f>"#
                            );
                            return Ok(self.delimited("(", ")", &[f]));
                        }
                        Ok(format!(
                            "<m:f><m:fPr>{c}</m:fPr><m:num>{num}</m:num><m:den>{den}</m:den></m:f>"
                        ))
                    }
                    "sqrt" => {
                        self.skip_spaces();
                        let deg = if self.peek() == Some(&Tok::Char('[')) {
                            self.pos += 1;
                            let mut deg = String::new();
                            loop {
                                self.skip_spaces();
                                if self.peek() == Some(&Tok::Char(']')) {
                                    self.pos += 1;
                                    break;
                                }
                                if self.peek().is_none() {
                                    return Err("unclosed \\sqrt[".into());
                                }
                                deg += &self.item(sty)?;
                            }
                            Some(deg)
                        } else {
                            None
                        };
                        let body = self.arg()?;
                        Ok(format!(
                            "<m:rad><m:radPr>{}{c}</m:radPr><m:deg>{}</m:deg><m:e>{body}</m:e></m:rad>",
                            if deg.is_none() {
                                r#"<m:degHide m:val="1"/>"#
                            } else {
                                ""
                            },
                            deg.unwrap_or_default()
                        ))
                    }
                    "overline" | "underline" => {
                        let body = self.arg()?;
                        Ok(format!(
                            r#"<m:bar><m:barPr><m:pos m:val="{}"/>{c}</m:barPr><m:e>{body}</m:e></m:bar>"#,
                            if name == "overline" { "top" } else { "bot" }
                        ))
                    }
                    "left" => {
                        let beg = self.delimiter()?;
                        let mut items = vec![self.expr(sty)?];
                        loop {
                            match self.next() {
                                Some(Tok::Cmd(c)) if c == "middle" => {
                                    self.delimiter()?;
                                    items.push(self.expr(sty)?);
                                }
                                Some(Tok::Cmd(c)) if c == "right" => break,
                                _ => return Err("\\left without \\right".into()),
                            }
                        }
                        let end = self.delimiter()?;
                        Ok(self.delimited(&beg, &end, &items))
                    }
                    "text" | "textrm" | "mathrm" | "textnormal" => {
                        let text = self.raw_arg()?;
                        Ok(self.run(&text, Some("p")))
                    }
                    "mathbf" | "textbf" | "boldsymbol" | "bm" => self.styled(Some("b")),
                    "mathit" | "textit" => self.styled(Some("i")),
                    "mathbb" => self.styled(Some("scr:double-struck")),
                    "mathcal" => self.styled(Some("scr:script")),
                    "mathfrak" => self.styled(Some("scr:fraktur")),
                    "mathsf" => self.styled(Some("scr:sans-serif")),
                    "mathtt" => self.styled(Some("scr:monospace")),
                    "begin" => self.environment(),
                    _ => Err(format!("unsupported LaTeX command \\{name}")),
                }
            }
            Some(Tok::Close) => Err("unbalanced braces in LaTeX".into()),
            Some(t) => Err(format!("unexpected {t:?} in LaTeX")),
            None => Err("LaTeX expression ended early".into()),
        }
    }

    fn styled(&mut self, sty: Sty) -> Result<String, String> {
        self.skip_spaces();
        if self.next() != Some(Tok::Open) {
            return Err("font commands take a {…} argument".into());
        }
        let body = self.expr(sty)?;
        self.expect_close()?;
        Ok(body)
    }
}

/// Strips one outer `$…$`, `$$…$$`, `\(…\)` or `\[…\]` pair.
fn strip_delimiters(latex: &str) -> &str {
    let t = latex.trim();
    for (a, b) in [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")] {
        if let Some(inner) = t.strip_prefix(a).and_then(|s| s.strip_suffix(b))
            && t.len() >= a.len() + b.len()
        {
            return inner.trim();
        }
    }
    t
}

/// Compiles LaTeX to `<m:oMath>…</m:oMath>`, styling every run with `rpr` (an `<a:rPr>`).
pub fn latex_to_omml(latex: &str, rpr: &str) -> Result<String, String> {
    let src = strip_delimiters(latex);
    if src.is_empty() {
        return Err("formula LaTeX must not be empty".into());
    }
    let mut p = Parser {
        toks: tokenize(src)?,
        pos: 0,
        rpr,
    };
    let body = p.expr(None)?;
    match p.next() {
        None => {}
        Some(Tok::NewRow) => return Err("use \\begin{aligned} for several lines".into()),
        Some(Tok::Close) => return Err("unbalanced braces in LaTeX".into()),
        Some(Tok::Amp) => return Err("& outside an environment".into()),
        Some(Tok::Cmd(c)) => return Err(format!("\\{c} without its opening command")),
        Some(t) => return Err(format!("unexpected {t:?} in LaTeX")),
    }
    Ok(format!("<m:oMath>{body}</m:oMath>"))
}

/// A `<g data-pptx-replace-with="formula">` block.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaSpec {
    pub latex: String,
    #[serde(default = "default_display")]
    pub display: String,
    /// SVG px.
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default)]
    pub color: Option<String>,
    /// `left` / `center` (default) / `right`.
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub bounds: Option<ChartBounds>,
}

fn default_display() -> String {
    "block".into()
}

fn default_font_size() -> f64 {
    32.0
}

pub fn is_formula_marker_group(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().name() == "g"
        && node.attribute("data-pptx-replace-with") == Some("formula")
}

/// `<a:rPr>` for math runs: size in SVG px, `RRGGBB` color, Cambria Math.
pub fn math_rpr(font_size_px: f64, color: &str) -> String {
    format!(
        r#"<a:rPr lang="en-US" sz="{}" dirty="0"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="Cambria Math"/><a:ea typeface="Cambria Math"/><a:cs typeface="Cambria Math"/></a:rPr>"#,
        ((font_size_px * 75.0).round() as i64).clamp(100, 400_000)
    )
}

/// Parses and compiles a formula block, returning the spec (color normalized) and bounds.
pub fn parse_formula_group(node: Node<'_, '_>) -> Result<(FormulaSpec, ChartBounds), String> {
    let meta = node
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "metadata")
        .ok_or("formula group must contain a direct <metadata type=\"application/json\"> child")?;
    let json: String = meta.children().filter_map(|n| n.text()).collect();
    let mut spec: FormulaSpec =
        serde_json::from_str(json.trim()).map_err(|e| format!("invalid formula JSON: {e}"))?;
    if spec.display != "block" {
        return Err("formula display must be \"block\"".into());
    }
    if !(spec.font_size.is_finite() && spec.font_size >= 1.34 && spec.font_size <= 400.0) {
        return Err("formula font_size must be 1.34..=400 px".into());
    }
    if let Some(c) = spec.color.as_mut() {
        *c = normalize_hex_color(c).ok_or_else(|| format!("invalid formula color {c:?}"))?;
    }
    if !matches!(
        spec.align.as_deref(),
        None | Some("left" | "center" | "right")
    ) {
        return Err("formula align must be left, center or right".into());
    }
    latex_to_omml(&spec.latex, "")?;
    let attr = |n: &str| {
        node.attribute(n)
            .or_else(|| node.attribute(n.replace("data-", "data-pptx-").as_str()))
            .and_then(|v| v.trim().parse::<f64>().ok())
    };
    let bounds = match (
        attr("data-x"),
        attr("data-y"),
        attr("data-width"),
        attr("data-height"),
    ) {
        (Some(x), Some(y), Some(width), Some(height)) => ChartBounds {
            x,
            y,
            width,
            height,
        },
        _ => spec
            .bounds
            .ok_or("formula group needs data-x/data-y/data-width/data-height or JSON bounds")?,
    };
    if ![bounds.x, bounds.y, bounds.width, bounds.height]
        .iter()
        .all(|v| v.is_finite())
        || bounds.width <= 0.0
        || bounds.height <= 0.0
    {
        return Err("formula bounds must be finite with positive size".into());
    }
    Ok((spec, bounds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn omml(latex: &str) -> String {
        latex_to_omml(latex, "").unwrap_or_else(|e| panic!("{latex}: {e}"))
    }

    #[test]
    fn compiles_core_structures() {
        let quad = omml(r"x = \frac{-b \pm \sqrt{b^2-4ac}}{2a}");
        assert!(quad.contains("<m:f><m:fPr>"));
        assert!(quad.contains(r#"<m:radPr><m:degHide m:val="1"/>"#));
        assert!(quad.contains("<m:t>±</m:t>") && quad.contains("<m:t>−</m:t>"));
        assert!(quad.contains("<m:sSup>"));

        let sum = omml(r"\sum_{i=1}^{n} x_i^2");
        assert!(sum.contains(r#"<m:chr m:val="∑"/><m:limLoc m:val="undOvr"/>"#));
        assert!(sum.contains("<m:sSubSup>"));
        let int = omml(r"\int_0^\infty e^{-x}\,dx");
        assert!(int.contains(r#"<m:limLoc m:val="subSup"/>"#));

        let lim = omml(r"\lim_{x \to 0} \frac{\sin x}{x}");
        assert!(lim.contains("<m:limLow>") && lim.contains("<m:func>"));

        let mat = omml(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
        assert!(mat.contains(r#"<m:begChr m:val="("/>"#));
        assert_eq!(mat.matches("<m:mr>").count(), 2);
        assert!(mat.contains(r#"<m:count m:val="2"/>"#));

        let cases = omml(r"f(x) = \begin{cases} x & x \ge 0 \\ -x & \text{otherwise} \end{cases}");
        assert!(cases.contains("<m:eqArr>") && cases.contains("otherwise"));

        let delim = omml(r"\left\{ \frac{a}{b} \right.");
        assert!(
            delim.contains(r#"<m:begChr m:val="{"/>"#) && delim.contains(r#"<m:endChr m:val=""/>"#)
        );
        assert!(omml(r"\mathbb{R}^n").contains(r#"<m:scr m:val="double-struck"/>"#));
        assert!(omml(r"\hat{y} + \overline{AB}").contains("<m:acc>"));
        assert!(omml(r"\sqrt[3]{x}").contains("<m:deg><m:r>"));
        assert_eq!(omml("$a$"), omml("a"));
    }

    #[test]
    fn rejects_unsupported_or_broken_latex() {
        for bad in [
            r"\frac{a}",
            r"\foo{x}",
            r"{a",
            r"a}",
            r"\left( a",
            r"\begin{tabular}x\end{tabular}",
            r"\begin{pmatrix} a \end{bmatrix}",
            "a % comment",
            r"x^1^2",
            "",
        ] {
            assert!(latex_to_omml(bad, "").is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn validator_reports_bad_formulas_and_links() {
        let codes = |body: &str| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{body}</svg>"#
            );
            crate::svg::validate_svg(&svg)
                .errors
                .into_iter()
                .map(|e| e.code)
                .collect::<Vec<_>>()
        };
        let bad_inline =
            r#"<text x="0" y="20"><tspan data-pptx-inline-formula="\nope">x</tspan></text>"#;
        assert!(codes(bad_inline).contains(&"invalid_formula".to_string()));
        let positioned =
            r#"<text x="0" y="20"><tspan x="5" data-pptx-inline-formula="a">a</tspan></text>"#;
        assert!(codes(positioned).contains(&"invalid_formula".to_string()));
        let bad_block = r#"<g data-pptx-replace-with="formula" data-x="0" data-y="0" data-width="10" data-height="10"><metadata type="application/json">{"latex":"\\frac{a}"}</metadata></g>"#;
        assert!(codes(bad_block).contains(&"invalid_formula".to_string()));
        let bad_link = r##"<a href="#intro"><rect width="10" height="10"/></a>"##;
        assert!(codes(bad_link).contains(&"invalid_hyperlink".to_string()));
        assert!(codes(r##"<a href="#slide-2"><rect width="10" height="10"/></a>"##).is_empty());
    }
}

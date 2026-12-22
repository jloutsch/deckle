// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-paper typography. The issue carries its own settings so a lock survives redesigns.
use crate::{
    Config, Gathered,
    masthead::{BUNDLED, MastheadFont},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Typeface {
    #[default]
    Serif,
    Sans,
    Mixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Regular,
    Airy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rules {
    #[default]
    Double,
    Fine,
    Bold,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pictures {
    #[default]
    Original,
    Mono,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Columns {
    One,
    #[default]
    Two,
    Three,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Opening {
    #[default]
    Plain,
    Dropcap,
    Strong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quotes {
    #[default]
    Ruled,
    Display,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separator {
    #[default]
    Line,
    Ornament,
    Space,
}

/// Only bundled faces can be embedded. Custom files remain the paper's own setting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    pub typography: Typeface,
    pub density: Density,
    pub columns: Columns,
    pub rules: Rules,
    pub pictures: Pictures,
    pub photo_width: crate::next::photo::Width,
    pub opening: Opening,
    pub quotes: Quotes,
    pub separator: Separator,
}

impl Config {
    pub fn design_for(&self, date: chrono::NaiveDate) -> Design {
        self.sunday_design
            .as_ref()
            .filter(|_| crate::newspaper::sunday(date))
            .or(self.design.as_ref())
            .cloned()
            .unwrap_or_default()
    }
}

impl Design {
    pub fn font<'a>(&self, default: &'a MastheadFont) -> &'a MastheadFont {
        BUNDLED
            .iter()
            .find(|f| Some(f.as_str()) == self.face.as_deref())
            .unwrap_or(default)
    }
    pub(crate) fn embed(&self) -> bool {
        BUNDLED
            .iter()
            .any(|f| Some(f.as_str()) == self.face.as_deref())
    }
    pub(crate) fn count(&self, large: bool) -> usize {
        match self.columns {
            Columns::One => 1,
            Columns::Two => 2,
            Columns::Three if large => 2,
            Columns::Three => 3,
        }
    }
    pub(crate) fn css(&self, large: bool) -> String {
        let mut css = crate::render::stylesheet(large);
        if *self == Self::default() {
            return css;
        }
        if self.embed() {
            css.push_str("@font-face { font-family: DeckleTitle; src: url('title.ttf'); }\n.paper { font-family: DeckleTitle, serif; font-weight: normal; }\n");
        }
        css.push_str(match self.typography {
            Typeface::Serif => "",
            Typeface::Sans => "body, h1, h2, h3 { font-family: sans-serif; }\n",
            Typeface::Mixed => {
                "h2, h3, .label, .issue, .section-head, table.cols a { font-family: sans-serif; }\n"
            }
        });
        css.push_str(match self.density{
            Density::Regular=>"",
            Density::Compact if large=>"",
            Density::Compact=>"body { line-height: 1.18; margin: 0 2%; } p { margin-bottom: 0.3em; } h2.lead { font-size: 1.4em; } table.cols td { padding: 0.25em; }\n",
            Density::Airy=>"body { line-height: 1.55; margin: 0 5%; } p { margin-bottom: 0.75em; } h2.lead { font-size: 1.95em; line-height: 1.12; } table.cols td { padding: 0.75em 0.4em; }\n"
        });
        let rule = match self.rules {
            Rules::Double => None,
            Rules::Fine => Some("1px solid black"),
            Rules::Bold => Some("3px solid black"),
            Rules::None => Some("none"),
        };
        if let Some(rule) = rule {
            css += &format!(
                ".masthead, .weather, ul.index li {{ border-bottom: {rule}; }} .section-head {{ border-bottom: {rule}; }} .section-head, .rule, .feature, table.cols td {{ border-top: {rule}; }}\n"
            );
        }
        css.push_str(match self.opening {
            Opening::Plain => "",
            Opening::Strong => "p.deckle-strong { font-weight: bold; }\n",
            Opening::Dropcap if large => "p.deckle-cap:first-letter { font-weight: bold; font-size: 1.55em; }\n",
            Opening::Dropcap => "p.deckle-cap:first-letter { float: left; font-size: 3em; font-weight: bold; line-height: 0.9; margin: 0.04em 0.08em 0 0; }\np.deckle-cap + * { clear: left; }\n",
        });
        if self.quotes == Quotes::Display {
            css.push_str("p.pull { border: 0; font-size: 1.45em; font-style: normal; font-weight: bold; line-height: 1.15; }\n");
        }
        if self.separator == Separator::Ornament {
            css.push_str("p.ornament { text-align: center; margin: 0.85em 0; font-weight: bold; page-break-after: avoid; }\n");
        } else if self.separator == Separator::Space {
            css.push_str(".story-space { height: 1.6em; }\n");
        }
        let width = match self.count(large) {
            1 => "100%",
            2 => "50%",
            _ => "33.33%",
        };
        css += &format!("table.cols td {{ width: {width}; }}\n");
        css
    }
}

impl Gathered {
    /// Apply only after issue edits so a selected photo still refers to the original index.
    pub(crate) fn style_pictures(&mut self) {
        let mode = self.edition.design.pictures;
        let width = self.edition.design.photo_width;
        for (i, section) in self.edition.sections.iter_mut().enumerate() {
            let magazine = section.key.starts_with("magazine:");
            if !magazine && !self.news.contains(&i) && self.reading != Some(i) {
                continue;
            }
            for article in &mut section.articles {
                let original = magazine || crate::next::pen::original(article);
                // Resolve inherited width on each proof, after the studio supplies its design.
                if original && !article.photos.is_empty() {
                    article.body = article.body.replace(
                        r#"class="pen-auto""#,
                        &format!(r#"class="{}""#, width.class()),
                    );
                }
                if mode == Pictures::None {
                    if original {
                        crate::next::photo::hide(article);
                    } else {
                        article.drop_photos_where(|_, _, _| true);
                    }
                } else if mode == Pictures::Mono {
                    for jpeg in &mut article.photos {
                        *jpeg = crate::article::gray_jpeg(jpeg);
                    }
                    for meta in &mut article.extra.photos {
                        meta.master = None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_leave_the_epub_alone_and_large_print_caps_density() {
        for large in [true, false] {
            assert_eq!(
                Design::default().css(large),
                crate::render::stylesheet(large)
            );
        }
        let design = Design {
            columns: Columns::Three,
            density: Density::Compact,
            ..Default::default()
        };
        assert_eq!(design.count(true), 2);
        assert_eq!(design.count(false), 3);
        assert!(!design.css(true).contains("line-height: 1.18"));
        assert!(design.css(false).contains("width: 33.33%"));
    }

    #[test]
    fn a_studio_face_never_loads_a_file() {
        let design = Design {
            face: Some("/tmp/other.ttf".into()),
            ..Default::default()
        };
        assert!(!design.embed());
        assert_eq!(design.font(&MastheadFont::Sans), &MastheadFont::Sans);
    }
}

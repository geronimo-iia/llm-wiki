use serde::{Deserialize, Serialize};

// ── Config enums ──────────────────────────────────────────────────────────────

/// Page display mode for CLI output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageMode {
    #[default]
    Flat,
    Hierarchical,
}
impl PageMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Hierarchical => "hierarchical",
        }
    }
}
impl std::fmt::Display for PageMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for PageMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "flat" => Ok(Self::Flat),
            "hierarchical" => Ok(Self::Hierarchical),
            other => Err(format!(
                "invalid value {other:?} for defaults.page_mode; allowed: flat, hierarchical"
            )),
        }
    }
}

/// Default CLI output format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
    Markdown,
}
impl OutputFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
            Self::Markdown => "markdown",
        }
    }
}
impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for OutputFormat {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "text" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            "markdown" => Ok(Self::Markdown),
            other => Err(format!(
                "invalid value {other:?} for defaults.output_format; allowed: text, json, markdown"
            )),
        }
    }
}

/// Validation strictness for unknown schema types.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TypeStrictness {
    #[default]
    Loose,
    Strict,
}
impl TypeStrictness {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Loose => "loose",
            Self::Strict => "strict",
        }
    }
}
impl std::fmt::Display for TypeStrictness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for TypeStrictness {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "loose" => Ok(Self::Loose),
            "strict" => Ok(Self::Strict),
            other => Err(format!(
                "invalid value {other:?} for validation.type_strictness; allowed: loose, strict"
            )),
        }
    }
}

/// Graph rendering output format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GraphFormat {
    #[default]
    Mermaid,
    Dot,
    Llms,
    Json,
}
impl GraphFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mermaid => "mermaid",
            Self::Dot => "dot",
            Self::Llms => "llms",
            Self::Json => "json",
        }
    }
}
impl std::fmt::Display for GraphFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for GraphFormat {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "mermaid" => Ok(Self::Mermaid),
            "dot" => Ok(Self::Dot),
            "llms" => Ok(Self::Llms),
            "json" => Ok(Self::Json),
            other => Err(format!(
                "invalid value {other:?} for graph.format; allowed: mermaid, dot, llms, json"
            )),
        }
    }
}

/// Tantivy tokenizer name.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tokenizer {
    #[default]
    EnStem,
    Raw,
    Simple,
    Default,
    Jieba,
}
impl Tokenizer {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::EnStem => "en_stem",
            Self::Raw => "raw",
            Self::Simple => "simple",
            Self::Default => "default",
            Self::Jieba => "jieba",
        }
    }
}
impl std::fmt::Display for Tokenizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for Tokenizer {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "en_stem" => Ok(Self::EnStem),
            "raw" => Ok(Self::Raw),
            "simple" => Ok(Self::Simple),
            "default" => Ok(Self::Default),
            "jieba" => Ok(Self::Jieba),
            other => Err(format!(
                "invalid value {other:?} for index.tokenizer; allowed: en_stem, raw, simple, default, jieba"
            )),
        }
    }
}

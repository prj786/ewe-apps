//! Syntax colours for quick look's text view: a small table-driven tokenizer
//! for the languages the old highlight.js build registered (bash, c, cpp, css,
//! diff, go, ini, java, javascript, json, kotlin, lua, markdown, php, python,
//! ruby, rust, scss, sql, swift, typescript, xml, yaml) under the same
//! extensions (`BY_EXTENSION` in textview.tsx). It runs on a worker over the
//! whole text once (2 MB in a few milliseconds), and the view colours each
//! line's spans with the tokens files.css gave the `hljs-*` classes ([`Tone`]).
//! Like the old view, text over 400 000 characters is shown plain.

use std::ops::Range;

/// What a span is, as files.css coloured the highlight.js classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// keyword, selector-tag, built_in, literal → `accent-text`
    Keyword,
    /// string, attr, template-tag → `success`
    String,
    /// number, symbol, variable → `warning`
    Number,
    /// title, function, section, name → `info`
    Title,
    /// type, class, meta → `ewellow-300`
    Type,
    /// comment, quote → `text-muted`, italic
    Comment,
    /// deletion → `danger`
    Deletion,
    /// addition → `success`
    Addition,
}

/// A language the view colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Bash,
    C,
    Cpp,
    Css,
    Scss,
    Diff,
    Go,
    Ini,
    Java,
    JavaScript,
    TypeScript,
    Json,
    Kotlin,
    Lua,
    Markdown,
    Php,
    Python,
    Ruby,
    Rust,
    Sql,
    Swift,
    Xml,
    Yaml,
}

/// A file name's extension in lower case ("" when it has none).
pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot < name.len() - 1 => name[dot + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Text longer than this is shown without colours (`body.length > 400_000`).
pub const MAX_CHARS: usize = 400_000;

impl Lang {
    /// The language of a file name (`languageFor`), `None` for plain text.
    pub fn for_name(name: &str) -> Option<Lang> {
        use Lang::*;
        let ext = extension_of(name);
        Some(match ext.as_str() {
            "sh" | "bash" | "zsh" | "fish" => Bash,
            "c" | "h" => C,
            "cpp" | "cc" | "hpp" => Cpp,
            "css" => Css,
            "scss" | "less" => Scss,
            "diff" | "patch" => Diff,
            "go" => Go,
            "ini" | "conf" | "cfg" | "toml" => Ini,
            "java" => Java,
            "js" | "mjs" | "cjs" | "jsx" | "qml" => JavaScript,
            "json" => Json,
            "kt" => Kotlin,
            "lua" => Lua,
            "md" | "markdown" => Markdown,
            "php" => Php,
            "py" => Python,
            "rb" => Ruby,
            "rs" => Rust,
            "sql" => Sql,
            "swift" => Swift,
            "ts" | "tsx" => TypeScript,
            "html" | "htm" | "xml" | "svg" | "vue" | "svelte" => Xml,
            "yaml" | "yml" => Yaml,
            _ => return None,
        })
    }
}

/// A code-like language's words and marks.
struct Spec {
    line: &'static [&'static str],
    block: &'static [(&'static str, &'static str)],
    strings: &'static [&'static str],
    keywords: &'static [&'static str],
    types: &'static [&'static str],
    builtins: &'static [&'static str],
    literals: &'static [&'static str],
    /// The next word after one of these is a title (`fn main`, `class Point`).
    titles_after: &'static [&'static str],
    /// The next word after one of these is a variable (`let n`).
    variables_after: &'static [&'static str],
    /// Capitalised words are types (`Point`, `String`).
    capital_types: bool,
    /// `name!` is a built-in (Rust macros).
    bang_builtins: bool,
    /// `@name` is meta (decorators, annotations).
    at_meta: bool,
    /// `$name` is a variable (shell, PHP).
    dollar_vars: bool,
    /// `#word` at a line's start is meta (the C preprocessor).
    hash_meta: bool,
    case_insensitive: bool,
}

const C_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "const",
    "continue",
    "default",
    "do",
    "else",
    "enum",
    "extern",
    "for",
    "goto",
    "if",
    "inline",
    "register",
    "restrict",
    "return",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "volatile",
    "while",
    "class",
    "namespace",
    "template",
    "typename",
    "public",
    "private",
    "protected",
    "virtual",
    "override",
    "new",
    "delete",
    "this",
    "using",
    "try",
    "catch",
    "throw",
    "operator",
    "friend",
    "constexpr",
    "noexcept",
    "explicit",
    "mutable",
];
const C_TYPES: &[&str] = &[
    "int", "char", "short", "long", "float", "double", "void", "unsigned", "signed", "bool",
    "size_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t",
    "uint64_t", "wchar_t", "auto",
];
const JS_KEYWORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "get",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "interface",
    "type",
    "enum",
    "implements",
    "private",
    "public",
    "protected",
    "readonly",
    "declare",
    "namespace",
    "abstract",
    "keyof",
    "property",
    "signal",
    "import",
];
const JS_TYPES: &[&str] = &[
    "string", "number", "boolean", "any", "unknown", "never", "object", "symbol", "bigint",
];
const JS_BUILTINS: &[&str] = &[
    "console", "window", "document", "Math", "JSON", "Promise", "Array", "Object", "String",
    "Number", "Boolean", "Map", "Set", "Error", "Date", "RegExp", "Symbol", "require", "module",
];
const LITERALS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity"];

fn spec(lang: Lang) -> Spec {
    use Lang::*;
    let base = Spec {
        line: &["//"],
        block: &[("/*", "*/")],
        strings: &["\"", "'"],
        keywords: &[],
        types: &[],
        builtins: &[],
        literals: LITERALS,
        titles_after: &[],
        variables_after: &[],
        capital_types: false,
        bang_builtins: false,
        at_meta: false,
        dollar_vars: false,
        hash_meta: false,
        case_insensitive: false,
    };
    match lang {
        C | Cpp => Spec {
            keywords: C_KEYWORDS,
            types: C_TYPES,
            builtins: &[
                "printf", "malloc", "free", "std", "cout", "cin", "endl", "NULL", "nullptr",
            ],
            titles_after: &["struct", "class", "enum", "union", "namespace"],
            hash_meta: true,
            literals: &["true", "false", "NULL", "nullptr"],
            ..base
        },
        Go => Spec {
            strings: &["\"", "'", "`"],
            keywords: &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "type",
                "var",
            ],
            types: &[
                "bool",
                "byte",
                "complex64",
                "complex128",
                "error",
                "float32",
                "float64",
                "int",
                "int8",
                "int16",
                "int32",
                "int64",
                "rune",
                "string",
                "uint",
                "uint8",
                "uint16",
                "uint32",
                "uint64",
                "uintptr",
            ],
            builtins: &[
                "append", "cap", "close", "copy", "delete", "len", "make", "new", "panic", "print",
                "println", "recover",
            ],
            literals: &["true", "false", "nil", "iota"],
            titles_after: &["func", "type"],
            ..base
        },
        Java | Kotlin => Spec {
            strings: &["\"\"\"", "\"", "'"],
            keywords: &[
                "abstract",
                "assert",
                "break",
                "case",
                "catch",
                "class",
                "continue",
                "default",
                "do",
                "else",
                "enum",
                "extends",
                "final",
                "finally",
                "for",
                "if",
                "implements",
                "import",
                "instanceof",
                "interface",
                "native",
                "new",
                "package",
                "private",
                "protected",
                "public",
                "return",
                "static",
                "super",
                "switch",
                "synchronized",
                "this",
                "throw",
                "throws",
                "try",
                "volatile",
                "while",
                "fun",
                "val",
                "var",
                "object",
                "when",
                "is",
                "in",
                "data",
                "sealed",
                "override",
                "open",
                "companion",
                "suspend",
                "internal",
                "lateinit",
                "typealias",
            ],
            types: &[
                "int", "long", "short", "byte", "char", "float", "double", "boolean", "void",
                "Int", "Long", "String", "Boolean", "Unit", "Any", "Double", "Float",
            ],
            literals: &["true", "false", "null"],
            titles_after: &["class", "interface", "enum", "fun", "object"],
            capital_types: false,
            at_meta: true,
            ..base
        },
        JavaScript | TypeScript => Spec {
            strings: &["\"", "'", "`"],
            keywords: JS_KEYWORDS,
            types: if lang == TypeScript { JS_TYPES } else { &[] },
            builtins: JS_BUILTINS,
            titles_after: &["function", "class", "interface", "type", "enum"],
            at_meta: true,
            ..base
        },
        Json => Spec {
            line: &[],
            block: &[],
            strings: &["\""],
            literals: &["true", "false", "null"],
            ..base
        },
        Rust => Spec {
            keywords: &[
                "as",
                "async",
                "await",
                "break",
                "const",
                "continue",
                "crate",
                "dyn",
                "else",
                "enum",
                "extern",
                "fn",
                "for",
                "if",
                "impl",
                "in",
                "let",
                "loop",
                "match",
                "mod",
                "move",
                "mut",
                "pub",
                "ref",
                "return",
                "self",
                "Self",
                "static",
                "struct",
                "super",
                "trait",
                "type",
                "unsafe",
                "use",
                "where",
                "while",
                "union",
                "macro_rules",
            ],
            types: &[
                "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128",
                "usize", "f32", "f64", "str", "char", "bool", "Box", "String", "Vec", "Option",
                "Result",
            ],
            builtins: &["Some", "None", "Ok", "Err"],
            literals: &["true", "false"],
            titles_after: &[
                "fn", "struct", "enum", "trait", "type", "union", "mod", "impl",
            ],
            variables_after: &["let"],
            bang_builtins: true,
            hash_meta: false,
            ..base
        },
        Swift => Spec {
            strings: &["\"\"\"", "\""],
            keywords: &[
                "associatedtype",
                "class",
                "deinit",
                "enum",
                "extension",
                "fileprivate",
                "func",
                "import",
                "init",
                "inout",
                "internal",
                "let",
                "open",
                "operator",
                "private",
                "protocol",
                "public",
                "static",
                "struct",
                "subscript",
                "typealias",
                "var",
                "break",
                "case",
                "continue",
                "default",
                "defer",
                "do",
                "else",
                "fallthrough",
                "for",
                "guard",
                "if",
                "in",
                "repeat",
                "return",
                "switch",
                "where",
                "while",
                "as",
                "catch",
                "is",
                "rethrows",
                "super",
                "self",
                "Self",
                "throw",
                "throws",
                "try",
                "async",
                "await",
                "some",
                "any",
                "override",
                "mutating",
                "weak",
                "lazy",
            ],
            types: &[
                "Int",
                "Double",
                "Float",
                "String",
                "Bool",
                "Character",
                "Array",
                "Dictionary",
                "Void",
            ],
            literals: &["true", "false", "nil"],
            titles_after: &["func", "class", "struct", "enum", "protocol", "extension"],
            at_meta: true,
            ..base
        },
        Php => Spec {
            line: &["//", "#"],
            keywords: &[
                "abstract",
                "and",
                "array",
                "as",
                "break",
                "case",
                "catch",
                "class",
                "clone",
                "const",
                "continue",
                "declare",
                "default",
                "do",
                "echo",
                "else",
                "elseif",
                "empty",
                "enddeclare",
                "endfor",
                "endforeach",
                "endif",
                "endswitch",
                "endwhile",
                "extends",
                "final",
                "finally",
                "fn",
                "for",
                "foreach",
                "function",
                "global",
                "if",
                "implements",
                "include",
                "include_once",
                "instanceof",
                "interface",
                "isset",
                "list",
                "match",
                "namespace",
                "new",
                "or",
                "print",
                "private",
                "protected",
                "public",
                "require",
                "require_once",
                "return",
                "static",
                "switch",
                "throw",
                "trait",
                "try",
                "unset",
                "use",
                "var",
                "while",
                "xor",
                "yield",
            ],
            literals: &["true", "false", "null", "TRUE", "FALSE", "NULL"],
            titles_after: &["function", "class", "interface", "trait"],
            dollar_vars: true,
            ..base
        },
        Python => Spec {
            line: &["#"],
            block: &[],
            strings: &["\"\"\"", "'''", "\"", "'"],
            keywords: &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
                "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
                "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
                "try", "while", "with", "yield", "match", "case",
            ],
            builtins: &[
                "print",
                "len",
                "range",
                "open",
                "str",
                "int",
                "float",
                "list",
                "dict",
                "set",
                "tuple",
                "bool",
                "isinstance",
                "super",
                "self",
                "enumerate",
                "zip",
                "map",
                "filter",
                "sorted",
                "type",
            ],
            literals: &["True", "False", "None"],
            titles_after: &["def", "class"],
            at_meta: true,
            ..base
        },
        Ruby => Spec {
            line: &["#"],
            block: &[("=begin", "=end")],
            strings: &["\"", "'"],
            keywords: &[
                "alias",
                "and",
                "begin",
                "break",
                "case",
                "class",
                "def",
                "defined?",
                "do",
                "else",
                "elsif",
                "end",
                "ensure",
                "for",
                "if",
                "in",
                "module",
                "next",
                "not",
                "or",
                "redo",
                "rescue",
                "retry",
                "return",
                "self",
                "super",
                "then",
                "undef",
                "unless",
                "until",
                "when",
                "while",
                "yield",
                "require",
                "include",
                "attr_reader",
                "attr_accessor",
                "puts",
            ],
            literals: &["true", "false", "nil"],
            titles_after: &["def", "class", "module"],
            ..base
        },
        Lua => Spec {
            line: &["--"],
            block: &[("--[[", "]]")],
            strings: &["[[", "\"", "'"],
            keywords: &[
                "and", "break", "do", "else", "elseif", "end", "for", "function", "goto", "if",
                "in", "local", "not", "or", "repeat", "return", "then", "until", "while",
            ],
            builtins: &[
                "print",
                "pairs",
                "ipairs",
                "require",
                "table",
                "string",
                "math",
                "type",
                "tostring",
                "tonumber",
                "setmetatable",
                "getmetatable",
                "error",
                "pcall",
            ],
            literals: &["true", "false", "nil"],
            titles_after: &["function"],
            ..base
        },
        Bash => Spec {
            line: &["#"],
            block: &[],
            strings: &["\"", "'"],
            keywords: &[
                "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case",
                "esac", "in", "function", "select", "time", "return", "local", "export",
                "readonly", "declare", "set", "unset", "shift", "source", "exit",
            ],
            builtins: &[
                "echo", "printf", "cd", "pwd", "read", "test", "eval", "exec", "trap", "wait",
                "kill", "alias", "type", "command", "builtin",
            ],
            literals: &["true", "false"],
            titles_after: &["function"],
            dollar_vars: true,
            ..base
        },
        Sql => Spec {
            line: &["--"],
            block: &[("/*", "*/")],
            strings: &["'", "\""],
            keywords: &[
                "select",
                "from",
                "where",
                "and",
                "or",
                "not",
                "insert",
                "into",
                "values",
                "update",
                "set",
                "delete",
                "create",
                "table",
                "drop",
                "alter",
                "add",
                "index",
                "primary",
                "key",
                "foreign",
                "references",
                "join",
                "left",
                "right",
                "inner",
                "outer",
                "on",
                "as",
                "group",
                "by",
                "order",
                "having",
                "limit",
                "offset",
                "union",
                "all",
                "distinct",
                "case",
                "when",
                "then",
                "else",
                "end",
                "is",
                "in",
                "like",
                "between",
                "exists",
                "view",
                "begin",
                "commit",
                "rollback",
                "default",
                "unique",
                "constraint",
                "if",
                "with",
                "returning",
                "desc",
                "asc",
            ],
            types: &[
                "int",
                "integer",
                "bigint",
                "smallint",
                "text",
                "varchar",
                "char",
                "boolean",
                "date",
                "timestamp",
                "real",
                "float",
                "double",
                "numeric",
                "decimal",
                "blob",
                "serial",
            ],
            builtins: &["count", "sum", "avg", "min", "max", "coalesce", "now"],
            literals: &["true", "false", "null"],
            case_insensitive: true,
            ..base
        },
        Css | Scss | Diff | Ini | Markdown | Xml | Yaml => base,
    }
}

/// The spans of `text` (byte ranges, not overlapping, in order).
pub fn highlight(text: &str, lang: Lang) -> Vec<(Range<usize>, Tone)> {
    if text.chars().count() > MAX_CHARS {
        return Vec::new();
    }
    let mut out = Vec::new();
    match lang {
        Lang::Diff => diff(text, &mut out),
        Lang::Ini => ini(text, &mut out),
        Lang::Yaml => yaml(text, &mut out),
        Lang::Markdown => markdown(text, &mut out),
        Lang::Xml => xml(text, &mut out),
        Lang::Css | Lang::Scss => css(text, &mut out),
        _ => code(text, &spec(lang), &mut out),
    }
    // in order, never overlapping, inside the text (where two met — a selector
    // around a comment — the one that starts first wins)
    out.sort_by_key(|(r, _)| r.start);
    let mut last = 0;
    out.retain(|(r, _)| {
        let keep = r.start >= last && r.end > r.start && r.end <= text.len();
        if keep {
            last = r.end;
        }
        keep
    });
    out
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The byte index after a number starting at `i` (0x1F, 1_000, 3.14e-2, 10u8).
fn number_end(b: &[u8], mut i: usize) -> usize {
    let start = i;
    if b[i] == b'0' && i + 1 < b.len() && matches!(b[i + 1], b'x' | b'X' | b'b' | b'B' | b'o') {
        i += 2;
    }
    while i < b.len() {
        let c = b[i];
        let exp = (c == b'+' || c == b'-') && i > start && matches!(b[i - 1], b'e' | b'E');
        let dot = c == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit();
        if c.is_ascii_alphanumeric() || c == b'_' || dot || exp {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// The end of a string opened by `delim` at `i` (past the closing mark, or the
/// line's end for a one-line string that never closes).
fn string_end(text: &str, i: usize, delim: &str) -> usize {
    let b = text.as_bytes();
    let mut j = i + delim.len();
    let multi = delim.len() > 1 || delim == "`";
    while j < b.len() {
        if b[j] == b'\\' && delim != "'''" && delim != "[[" {
            j += 2;
            continue;
        }
        if !multi && b[j] == b'\n' {
            return j;
        }
        let close = if delim == "[[" { "]]" } else { delim };
        // bytes, not `str`: `j` steps through the middle of a character
        if b[j..].starts_with(close.as_bytes()) {
            return j + close.len();
        }
        j += 1;
    }
    b.len()
}

fn code(text: &str, s: &Spec, out: &mut Vec<(Range<usize>, Tone)>) {
    let b = text.as_bytes();
    let mut i = 0;
    let mut line_start = true;
    let mut next_title = false;
    let mut next_variable = false;
    let has = |list: &[&str], w: &str| {
        if s.case_insensitive {
            list.iter().any(|k| k.eq_ignore_ascii_case(w))
        } else {
            list.contains(&w)
        }
    };
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line_start = true;
            i += 1;
            continue;
        }
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
            continue;
        }
        let rest = &text[i..];
        // comments
        if let Some((open, close)) = s.block.iter().find(|(open, _)| rest.starts_with(open)) {
            let end = rest[open.len()..]
                .find(close)
                .map_or(b.len(), |k| i + open.len() + k + close.len());
            out.push((i..end, Tone::Comment));
            i = end;
            line_start = false;
            continue;
        }
        if s.line.iter().any(|l| rest.starts_with(l)) {
            let end = rest.find('\n').map_or(b.len(), |k| i + k);
            out.push((i..end, Tone::Comment));
            i = end;
            continue;
        }
        if s.hash_meta && line_start && c == b'#' {
            let end = rest.find('\n').map_or(b.len(), |k| i + k);
            out.push((i..end, Tone::Type));
            i = end;
            continue;
        }
        line_start = false;
        // strings
        if let Some(d) = s.strings.iter().find(|d| rest.starts_with(**d)) {
            let end = string_end(text, i, d);
            out.push((i..end, Tone::String));
            i = end;
            continue;
        }
        if c.is_ascii_digit() {
            let end = number_end(b, i);
            out.push((i..end, Tone::Number));
            i = end;
            continue;
        }
        if (s.at_meta && c == b'@') || (s.dollar_vars && c == b'$') {
            let mut j = i + 1;
            if s.dollar_vars && j < b.len() && b[j] == b'{' {
                j = rest.find('}').map_or(b.len(), |k| i + k + 1);
            } else {
                while let Some(ch) = text[j..]
                    .chars()
                    .next()
                    .filter(|ch| is_ident(*ch) || *ch == '.')
                {
                    j += ch.len_utf8();
                }
            }
            if j > i + 1 {
                out.push((i..j, if c == b'@' { Tone::Type } else { Tone::Number }));
                i = j;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        if is_ident_start(ch) {
            let mut j = i;
            while let Some(ch) = text[j..].chars().next().filter(|ch| is_ident(*ch)) {
                j += ch.len_utf8();
            }
            let word = &text[i..j];
            let tone = if next_title {
                Some(Tone::Title)
            } else if next_variable && !has(s.keywords, word) {
                Some(Tone::Number)
            } else if s.bang_builtins && b.get(j) == Some(&b'!') && b.get(j + 1) != Some(&b'=') {
                j += 1;
                Some(Tone::Keyword)
            } else if has(s.keywords, word) || has(s.builtins, word) || has(s.literals, word) {
                Some(Tone::Keyword)
            } else if has(s.types, word) || (s.capital_types && ch.is_uppercase()) {
                Some(Tone::Type)
            } else {
                None
            };
            if next_variable && word != "mut" {
                next_variable = false;
            }
            next_title = has(s.titles_after, word) && tone != Some(Tone::Title);
            if has(s.variables_after, word) {
                next_variable = true;
            }
            if let Some(t) = tone {
                out.push((i..j, t));
            }
            i = j;
            continue;
        }
        // punctuation ends "the next word is a title" (`fn (`, `class {`)
        if !matches!(c, b'*' | b'&' | b'<') {
            next_title = false;
        }
        i += ch.len_utf8();
    }
}

/// Each line of `text` with its byte offset.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |l| {
        let start = at;
        at += l.len();
        (start, l.trim_end_matches(['\n', '\r']))
    })
}

fn diff(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    for (at, l) in lines(text) {
        let tone = if l.starts_with("+++") || l.starts_with("---") || l.starts_with("@@") {
            Some(Tone::Type)
        } else if l.starts_with('+') {
            Some(Tone::Addition)
        } else if l.starts_with('-') {
            Some(Tone::Deletion)
        } else {
            None
        };
        if let Some(t) = tone {
            out.push((at..at + l.len(), t));
        }
    }
}

/// `key = value` lines: the key an attribute, the value a string, number or literal.
fn value(at: usize, v: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    let t = v.trim_start();
    let at = at + (v.len() - t.len());
    let t = t.trim_end();
    if t.is_empty() {
        return;
    }
    let tone = if t.starts_with('"') || t.starts_with('\'') {
        Tone::String
    } else if t.parse::<f64>().is_ok() {
        Tone::Number
    } else if matches!(
        t,
        "true" | "false" | "yes" | "no" | "null" | "on" | "off" | "~"
    ) {
        Tone::Keyword
    } else {
        return;
    };
    out.push((at..at + t.len(), tone));
}

fn ini(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    for (at, l) in lines(text) {
        let t = l.trim_start();
        let off = at + (l.len() - t.len());
        if t.starts_with('#') || t.starts_with(';') {
            out.push((off..at + l.len(), Tone::Comment));
        } else if t.starts_with('[') {
            out.push((off..at + l.len(), Tone::Title));
        } else if let Some(eq) = l.find('=') {
            let key = l[..eq].trim_end();
            if !key.trim().is_empty() {
                out.push((off..at + key.len(), Tone::String));
            }
            value(at + eq + 1, &l[eq + 1..], out);
        }
    }
}

fn yaml(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    for (at, l) in lines(text) {
        let t = l.trim_start();
        let off = at + (l.len() - t.len());
        if t.starts_with('#') {
            out.push((off..at + l.len(), Tone::Comment));
            continue;
        }
        if t == "---" || t == "..." {
            out.push((off..at + l.len(), Tone::Type));
            continue;
        }
        let body = t.strip_prefix("- ").unwrap_or(t);
        let boff = at + (l.len() - body.len());
        match body
            .find(": ")
            .or_else(|| body.strip_suffix(':').map(|k| k.len()))
        {
            Some(colon) if !body.starts_with('"') && !body.starts_with('\'') => {
                out.push((boff..boff + colon, Tone::String));
                let rest = &body[colon + 1..];
                let (rest, cut) = match rest.find(" #") {
                    Some(h) => (&rest[..h], Some(boff + colon + 1 + h)),
                    None => (rest, None),
                };
                value(boff + colon + 1, rest, out);
                if let Some(h) = cut {
                    out.push((h + 1..at + l.len(), Tone::Comment));
                }
            }
            _ => value(boff, body, out),
        }
    }
}

fn markdown(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    let mut fenced = false;
    for (at, l) in lines(text) {
        let t = l.trim_start();
        let off = at + (l.len() - t.len());
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            out.push((off..at + l.len(), Tone::Comment));
            continue;
        }
        if fenced {
            out.push((at..at + l.len(), Tone::String));
            continue;
        }
        if t.starts_with('#') {
            out.push((off..at + l.len(), Tone::Title));
            continue;
        }
        if t.starts_with('>') {
            out.push((off..at + l.len(), Tone::Comment));
            continue;
        }
        if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) {
            out.push((off..off + 1, Tone::Number));
            let _ = rest;
        }
        // `code`, **strong**, [links](…)
        let b = l.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'`' => {
                    let end = l[i + 1..].find('`').map_or(l.len(), |k| i + 2 + k);
                    out.push((at + i..at + end, Tone::String));
                    i = end;
                }
                b'*' | b'_' if l[i..].starts_with("**") || l[i..].starts_with("__") => {
                    let mark = &l[i..i + 2];
                    match l[i + 2..].find(mark) {
                        Some(k) => {
                            out.push((at + i..at + i + 4 + k, Tone::Keyword));
                            i += 4 + k;
                        }
                        None => i += 2,
                    }
                }
                b'[' => match l[i..].find("](") {
                    Some(k) => {
                        let close = l[i + k..].find(')').map_or(l.len(), |c| i + k + c + 1);
                        out.push((at + i..at + i + k + 1, Tone::Title));
                        out.push((at + i + k + 1..at + close, Tone::String));
                        i = close;
                    }
                    None => i += 1,
                },
                _ => i += l[i..].chars().next().map_or(1, char::len_utf8),
            }
        }
    }
}

fn xml(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"<!--") {
            let end = text[i..].find("-->").map_or(b.len(), |k| i + k + 3);
            out.push((i..end, Tone::Comment));
            i = end;
        } else if b[i] == b'<' {
            // the tag's name, then attributes and their values, up to '>'
            let mut j = i + 1;
            if j < b.len() && matches!(b[j], b'/' | b'!' | b'?') {
                j += 1;
            }
            let name_start = j;
            while j < b.len()
                && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'-' | b':' | b'_' | b'.'))
            {
                j += 1;
            }
            if j > name_start {
                out.push((name_start..j, Tone::Title));
            }
            while j < b.len() && b[j] != b'>' {
                if b[j] == b'"' || b[j] == b'\'' {
                    let q = b[j];
                    let end = text[j + 1..].find(q as char).map_or(b.len(), |k| j + k + 2);
                    out.push((j..end, Tone::String));
                    j = end;
                } else if b[j].is_ascii_alphabetic() {
                    let s = j;
                    while j < b.len()
                        && (b[j].is_ascii_alphanumeric()
                            || matches!(b[j], b'-' | b':' | b'_' | b'@' | b'.'))
                    {
                        j += 1;
                    }
                    out.push((s..j, Tone::Number));
                } else {
                    j += 1;
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
}

fn css(text: &str, out: &mut Vec<(Range<usize>, Tone)>) {
    let b = text.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    let mut sel_start: Option<usize> = None;
    while i < b.len() {
        let c = b[i];
        if text[i..].starts_with("/*") {
            let end = text[i + 2..].find("*/").map_or(b.len(), |k| i + 4 + k);
            out.push((i..end, Tone::Comment));
            i = end;
            continue;
        }
        if text[i..].starts_with("//") {
            let end = text[i..].find('\n').map_or(b.len(), |k| i + k);
            out.push((i..end, Tone::Comment));
            i = end;
            continue;
        }
        match c {
            b'"' | b'\'' => {
                let end = string_end(text, i, if c == b'"' { "\"" } else { "'" });
                out.push((i..end, Tone::String));
                i = end;
                continue;
            }
            b'{' => {
                if let Some(s) = sel_start.take() {
                    let sel = text[s..i].trim_end();
                    out.push((s..s + sel.len(), Tone::Keyword));
                }
                depth += 1;
            }
            b'}' => depth = depth.saturating_sub(1),
            b';' => {}
            _ if c.is_ascii_digit() && depth > 0 => {
                let end = number_end(b, i);
                out.push((i..end, Tone::Number));
                i = end;
                continue;
            }
            b'@' | b'$' => {
                let mut j = i + 1;
                while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'-' || b[j] == b'_')
                {
                    j += 1;
                }
                out.push((i..j, Tone::Number));
                i = j;
                continue;
            }
            _ if !c.is_ascii_whitespace() => {
                // a property name inside a block (`color:`), a selector outside
                let rest = &text[i..];
                let colon = rest.find(':');
                let line_end = rest.find(['\n', ';', '{', '}']).unwrap_or(rest.len());
                if depth > 0
                    && let Some(k) = colon.filter(|k| {
                        *k < line_end && rest[..*k].chars().all(|c| c.is_alphanumeric() || c == '-')
                    })
                {
                    out.push((i..i + k, Tone::String));
                    i += k + 1;
                    continue;
                }
                if sel_start.is_none() && (depth == 0 || colon.is_none_or(|k| k > line_end)) {
                    sel_start = Some(i);
                }
            }
            _ => {}
        }
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(text: &str, lang: Lang) -> Vec<(&str, Tone)> {
        highlight(text, lang)
            .into_iter()
            .map(|(r, t)| (&text[r], t))
            .collect()
    }

    #[test]
    fn extensions_pick_the_old_languages() {
        assert_eq!(Lang::for_name("main.rs"), Some(Lang::Rust));
        assert_eq!(Lang::for_name("App.TSX"), Some(Lang::TypeScript));
        assert_eq!(Lang::for_name("Cargo.toml"), Some(Lang::Ini));
        assert_eq!(Lang::for_name("shell.qml"), Some(Lang::JavaScript));
        assert_eq!(Lang::for_name("notes.txt"), None);
    }

    #[test]
    fn rust_reads_like_highlight_js() {
        let src = "fn main() {\n    // a comment\n    let n = 42;\n    println!(\"hi {}\", n);\n}\nstruct Point { x: f32 }\n";
        let t = tones(src, Lang::Rust);
        assert!(t.contains(&("fn", Tone::Keyword)));
        assert!(t.contains(&("main", Tone::Title)));
        assert!(t.contains(&("// a comment", Tone::Comment)));
        assert!(
            t.contains(&("n", Tone::Number)),
            "let n is a variable: {t:?}"
        );
        assert!(t.contains(&("42", Tone::Number)));
        assert!(t.contains(&("println!", Tone::Keyword)));
        assert!(t.contains(&("\"hi {}\"", Tone::String)));
        assert!(t.contains(&("Point", Tone::Title)));
        assert!(t.contains(&("f32", Tone::Type)));
    }

    #[test]
    fn block_comments_and_strings_span_lines() {
        let src = "a = \"\"\"one\ntwo\"\"\"\n/* x */";
        let t = tones(src, Lang::Python);
        assert!(t.contains(&("\"\"\"one\ntwo\"\"\"", Tone::String)), "{t:?}");
        let c = tones("int x; /* a\nb */ y", Lang::C);
        assert!(c.contains(&("/* a\nb */", Tone::Comment)));
        assert!(c.contains(&("int", Tone::Type)));
    }

    #[test]
    fn markup_config_and_diffs() {
        let x = tones("<a href=\"x\">t</a>", Lang::Xml);
        assert!(x.contains(&("a", Tone::Title)));
        assert!(x.contains(&("href", Tone::Number)));
        assert!(x.contains(&("\"x\"", Tone::String)));
        let i = tones("[core]\nname = \"ewe\"\nn = 3\n# c", Lang::Ini);
        assert!(i.contains(&("[core]", Tone::Title)));
        assert!(i.contains(&("name", Tone::String)));
        assert!(i.contains(&("3", Tone::Number)));
        assert!(i.contains(&("# c", Tone::Comment)));
        let d = tones("@@ -1 +1 @@\n-old\n+new\n same", Lang::Diff);
        assert_eq!(d.len(), 3);
        assert!(d.contains(&("+new", Tone::Addition)));
        let y = tones("key: value\nn: 2 # two", Lang::Yaml);
        assert!(y.contains(&("key", Tone::String)));
        assert!(y.contains(&("2", Tone::Number)));
        assert!(y.contains(&("# two", Tone::Comment)));
        let m = tones("# Title\nSome `code` and **bold**.", Lang::Markdown);
        assert!(m.contains(&("# Title", Tone::Title)));
        assert!(m.contains(&("`code`", Tone::String)));
        assert!(m.contains(&("**bold**", Tone::Keyword)));
        let c = tones(".a > b { color: red; width: 10px }", Lang::Css);
        assert!(c.contains(&(".a > b", Tone::Keyword)), "{c:?}");
        assert!(c.contains(&("color", Tone::String)));
        assert!(c.contains(&("10px", Tone::Number)));
    }

    #[test]
    fn every_language_survives_any_text() {
        use Lang::*;
        let src = "ქართ \"ul\\\" 'x' `y` /* a\n — */ <a b=\"ü\">ß</a> # h\n- k: v ü\n[s]\nk = \"日本\"\n@@ -1 +1 @@\n+ü\n-ö\n**b** [l](u) $v ${w} @d 0x1F 1e-3 ü!";
        for lang in [
            Bash, C, Cpp, Css, Scss, Diff, Go, Ini, Java, JavaScript, TypeScript, Json, Kotlin,
            Lua, Markdown, Php, Python, Ruby, Rust, Sql, Swift, Xml, Yaml,
        ] {
            for cut in 0..src.len() {
                if !src.is_char_boundary(cut) {
                    continue;
                }
                let part = &src[..cut];
                let mut last = 0;
                for (r, _) in highlight(part, lang) {
                    assert!(r.start >= last && r.end <= part.len(), "{lang:?} {r:?}");
                    assert!(part.is_char_boundary(r.start) && part.is_char_boundary(r.end));
                    last = r.end;
                }
            }
        }
    }

    #[test]
    fn spans_never_overlap_and_stay_on_char_boundaries() {
        let src = "let s = \"ქართული\"; // კომენტარი\nfn f() {}";
        let spans = highlight(src, Lang::Rust);
        let mut last = 0;
        for (r, _) in spans {
            assert!(r.start >= last && r.end <= src.len());
            assert!(src.is_char_boundary(r.start) && src.is_char_boundary(r.end));
            last = r.end;
        }
    }
}

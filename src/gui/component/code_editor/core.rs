use super::{EditorLanguage, LANGUAGES};
use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    App,
    component::{
        Theme,
        highlighter::{HighlightTheme, LanguageRegistry},
    },
};
use std::{path::Path, sync::Arc};

pub(super) fn configure_gutter(
    state: &mut gpui_kit::component::input::EditorState,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<gpui_kit::component::input::EditorState>,
) {
    // Draw guides in our overlay so column zero is a continuous gutter
    // boundary rather than a block-dependent indent guide through the text.
    state.set_indent_guides(false, window, cx);
    // Retained even when the handle is dropped. update_gutter sizes this
    // initial strip from the font metrics before the editor is laid out.
    state.set_gutter_decorations_width(gpui_kit::px(12.), cx);
    state.create_gutter_decorations_collection(vec![], cx);
}

pub(super) fn gutter_decorations_width(
    lines: usize,
    window: &mut gpui_kit::Window,
    cx: &App,
) -> gpui_kit::Pixels {
    use gpui_kit::component::ActiveTheme as _;
    let theme = cx.theme();
    let digits = (lines.max(1).ilog10() as usize + 1).clamp(3, 7);
    let number_width = window
        .text_system()
        .shape_line(
            "+".repeat(digits).into(),
            theme.mono_font_size,
            &[gpui_kit::TextRun {
                len: digits,
                font: gpui_kit::font(theme.mono_font_family.clone()),
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        )
        .width;
    // IDEA's compact 70px gutter contains both the numbers and fold controls.
    // GPUI reserves 18px for folding, 6px before text and a 4px decoration gap.
    (gpui_kit::px(70. - 18. - 6. - 4.) - number_width).max(gpui_kit::px(12.))
}

pub(crate) fn language_for_path(path: &Path) -> &'static str {
    language_definition(path).map_or("plaintext", |language| language.name)
}

pub(crate) fn language_definition(path: &Path) -> Option<&'static EditorLanguage> {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("CMakeLists.txt"))
    {
        return LANGUAGES.iter().find(|language| language.name == "cmake");
    }
    let extension = path.extension()?.to_str()?;
    LANGUAGES.iter().find(|language| {
        language
            .extensions
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub(crate) fn install(cx: &mut App) -> Result<()> {
    // Palette reference: JetBrains/intellij-community, expUI_lightScheme.xml.
    let theme_bytes =
        crate::infrastructure::assets::load("editor/idea-light.json").unwrap_or_else(|| {
            std::borrow::Cow::Borrowed(include_bytes!("../../../../assets/editor/idea-light.json"))
        });
    let theme: HighlightTheme =
        serde_json::from_slice(&theme_bytes).context("IDEA 浅色代码配色格式无效")?;

    let registry = LanguageRegistry::singleton();
    for language in LANGUAGES {
        let config = registry
            .language(language.name)
            .with_context(|| format!("{} 语法解析器未启用，请检查对应语言特性", language.label))?;
        ensure!(config.has_grammar(), "{} 缺少语法解析器", language.label);
    }

    let mut c = registry.language("c").context("C 语法解析器未启用")?;
    c.highlights = c
        .highlights
        .replace("@delimiter", "@punctuation.delimiter")
        .replace("(primitive_type) @type", "(primitive_type) @keyword")
        .replace("(char_literal) @number", "(char_literal) @string")
        .into();
    registry.register("c", &c);

    // The bundled C++ query contains only additions to C, so retain the C rules.
    let mut cpp = registry.language("cpp").context("C++ 语法解析器未启用")?;
    let cpp_additions = cpp.highlights.replace("(auto) @type", "(auto) @keyword");
    cpp.highlights = format!(
        "{}\n{}\n(this) @keyword\n[(true) (false) (null)] @keyword\n((namespace_identifier) @variable.special\n  (#match? @variable.special \"^[a-z_]\"))\n",
        c.highlights, cpp_additions
    )
    .into();
    registry.register("cpp", &cpp);

    // gpui-component provides the CMake parser with an empty highlight query.
    let mut cmake = registry
        .language("cmake")
        .context("CMake 语法解析器未启用")?;
    cmake.highlights = include_str!("../../../../assets/editor/cmake-highlights.scm").into();
    registry.register("cmake", &cmake);

    let mut rust = registry.language("rust").context("Rust 语法解析器未启用")?;
    // Adapt the bundled Rust query to the theme's distinct semantic categories.
    // The default query groups numeric and boolean literals under `constant`.
    let rust_base = rust
        .highlights
        .replace(
            "(boolean_literal) @constant.builtin",
            "(boolean_literal) @boolean",
        )
        .replace(
            "(integer_literal) @constant.builtin",
            "(integer_literal) @number",
        )
        .replace(
            "(float_literal) @constant.builtin",
            "(float_literal) @number",
        )
        .replace(
            "(escape_sequence) @escape",
            "(escape_sequence) @string.escape",
        )
        .replace("(self) @variable.builtin", "(self) @keyword")
        .replace("@type.builtin", "@keyword")
        .replace("@function.macro", "@preproc");
    rust.highlights = format!(
        "{rust_base}\n\
        (scoped_type_identifier path: (identifier) @variable.special (#match? @variable.special \"^[a-z_]\"))\n\
        (scoped_identifier path: (identifier) @variable.special (#match? @variable.special \"^[a-z_]\"))\n"
    )
    .into();
    registry.register("rust", &rust);

    let mut python = registry
        .language("python")
        .context("Python 语法解析器未启用")?;
    let python_base = python
        .highlights
        .replace("@constant.builtin", "@keyword")
        .replace("@escape", "@string.escape")
        .replace("(decorator) @function", "(decorator) @attribute")
        .replace(
            "(decorator\n  (identifier) @function)",
            "(decorator\n  (identifier) @attribute)",
        );
    python.highlights = format!(
        "{python_base}\n\
        (type (identifier) @keyword (#match? @keyword \"^(int|float|str|bool|bytes|list|dict|set|tuple|object|None)$\"))\n"
    )
    .into();
    registry.register("python", &python);

    let mut php = registry.language("php").context("PHP 语法解析器未启用")?;
    php.highlights = php
        .highlights
        .replace("@module.builtin", "@keyword")
        .replace("@module", "@variable.special")
        .replace("@type.builtin", "@keyword")
        .replace("@variable.member", "@property")
        .into();
    registry.register("php", &php);

    let mut javascript = registry
        .language("javascript")
        .context("JavaScript 语法解析器未启用")?;
    let javascript_query = adapt_javascript(&javascript.highlights);
    let jsx_query = include_str!("../../../../assets/editor/jsx-highlights.scm");
    javascript.highlights = format!("{javascript_query}\n{jsx_query}").into();
    registry.register("javascript", &javascript);

    let mut typescript = registry
        .language("typescript")
        .context("TypeScript 语法解析器未启用")?;
    typescript.highlights = adapt_javascript(&typescript.highlights).into();
    registry.register("typescript", &typescript);

    // The bundled TSX query only covers TypeScript additions. Include the full
    // TypeScript/JavaScript query so TSX expressions and JSX tags are highlighted.
    let mut tsx = registry.language("tsx").context("TSX 语法解析器未启用")?;
    tsx.highlights = format!("{}\n{jsx_query}", typescript.highlights).into();
    tsx.injections = typescript.injections.clone();
    tsx.injection_languages = typescript.injection_languages.clone();
    registry.register("tsx", &tsx);

    let mut java = registry.language("java").context("Java 语法解析器未启用")?;
    java.highlights = java
        .highlights
        .replace("@constant.builtin", "@keyword")
        .replace("@type.builtin", "@keyword")
        .replace("(this) @variable.builtin", "(this) @keyword")
        .replace("(super) @function.builtin", "(super) @keyword")
        .into();
    registry.register("java", &java);

    let mut go = registry.language("go").context("Go 语法解析器未启用")?;
    let go_base = go
        .highlights
        .replace("@variable.member", "@property")
        .replace("@constant.builtin", "@keyword")
        .replace("@namespace", "@variable.special");
    go.highlights = format!(
        "{go_base}\n\
        ((type_identifier) @keyword\n  (#match? @keyword \"^(any|bool|byte|comparable|complex64|complex128|error|float32|float64|int|int8|int16|int32|int64|rune|string|uint|uint8|uint16|uint32|uint64|uintptr)$\"))\n\
        (qualified_type package: (package_identifier) @variable.special name: (type_identifier) @type)\n"
    )
    .into();
    registry.register("go", &go);

    let mut markdown = registry
        .language("markdown")
        .context("Markdown 语法解析器未启用")?;
    markdown.highlights = markdown
        .highlights
        .replace("@text.uri", "@link_uri")
        .replace("@text.reference", "@link_text")
        .into();
    registry.register("markdown", &markdown);

    let mut html = registry.language("html").context("HTML 语法解析器未启用")?;
    html.highlights = html
        .highlights
        .replace("(doctype) @constant", "(doctype) @tag.doctype")
        .into();
    registry.register("html", &html);

    Theme::update(cx, |current| current.highlight_theme = Arc::new(theme));
    let languages: Vec<_> = LANGUAGES.iter().map(|language| language.name).collect();
    tracing::info!(
        ?languages,
        theme = "IDEA Light",
        "code highlighting initialized"
    );
    Ok(())
}

fn adapt_javascript(query: &str) -> String {
    let query = query
        .replace("@constant.builtin", "@keyword")
        .replace("@type.builtin", "@keyword")
        .replace("(this) @variable.builtin", "(this) @keyword")
        .replace("(super) @variable.builtin", "(super) @keyword");
    format!("{query}\n(escape_sequence) @string.escape\n")
}

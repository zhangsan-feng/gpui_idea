use super::*;
use crate::domain::document::TextEncoding;
use crate::gui::component::menu::item;
use encoding_rs::{
    BIG5, EUC_JP, EUC_KR, Encoding, GB18030, GBK, ISO_2022_JP, KOI8_R, SHIFT_JIS, UTF_8, UTF_16BE,
    UTF_16LE, WINDOWS_1251, WINDOWS_1252,
};
use gpui_kit::base::Disableable;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
};

const ENCODINGS: &[&Encoding] = &[
    UTF_8,
    UTF_16LE,
    UTF_16BE,
    GB18030,
    GBK,
    BIG5,
    SHIFT_JIS,
    EUC_JP,
    ISO_2022_JP,
    EUC_KR,
    WINDOWS_1252,
    WINDOWS_1251,
    KOI8_R,
];

impl BottomSidebar {
    pub(super) fn encoding_control(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let editor = self.peer_editor(cx);
        let state = &editor.read(cx).state;
        let file = state.selected_file.clone();
        if !state.open_files.contains(&file) {
            return None;
        }
        let document = self.active_document(cx);
        let current = document.as_ref().map(|doc| doc.format.encoding);
        let label = current.map_or("选择编码", TextEncoding::label);
        let busy = state.loading_files.contains(&file)
            || state.saving_files.contains(&file)
            || document.as_ref().is_some_and(|doc| doc.saving);
        let can_reopen = !document.as_ref().is_some_and(|doc| doc.dirty());
        let can_convert = current.is_some() && !state.external_source_files.contains(&file);
        let editor = editor.downgrade();
        Some(
            Button::new("document-encoding")
                .ghost()
                .h(px(24.))
                .px_1p5()
                .flex_shrink_0()
                .text_size(crate::gui::component::appearance::ui_text_size(11.))
                .text_color(crate::component::appearance::foreground(MUTED))
                .disabled(busy)
                .tooltip("文件编码")
                .label(label)
                .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                    let reopen = PopupMenu::build(window, cx, |menu, _, _| {
                        let mut menu = menu.min_w(px(158.)).max_h(px(320.)).scrollable(true);
                        for codec in ENCODINGS.iter().copied() {
                            let encoding = TextEncoding { codec, bom: false };
                            let file = file.clone();
                            menu = menu.item(item(
                                encoding.label(),
                                can_reopen,
                                current.is_some_and(|active| active.codec == codec),
                                &editor,
                                move |editor, window, cx| {
                                    editor.reopen_file_with_encoding(
                                        file.clone(),
                                        codec,
                                        window,
                                        cx,
                                    );
                                },
                            ));
                        }
                        menu
                    });
                    let mut menu = menu.min_w(px(188.)).item(
                        PopupMenuItem::submenu("以编码重新打开", reopen).disabled(!can_reopen),
                    );
                    if !can_reopen {
                        menu = menu.item(PopupMenuItem::new("请先保存修改").disabled(true));
                    }
                    if can_convert {
                        let convert = PopupMenu::build(window, cx, |menu, _, _| {
                            let mut menu = menu.min_w(px(158.)).max_h(px(320.)).scrollable(true);
                            for codec in ENCODINGS.iter().copied() {
                                let bom_options: &[bool] =
                                    if matches!(codec.name(), "UTF-8" | "UTF-16LE" | "UTF-16BE") {
                                        &[false, true]
                                    } else {
                                        &[false]
                                    };
                                for &bom in bom_options {
                                    let encoding = TextEncoding { codec, bom };
                                    let file = file.clone();
                                    let selected = current == Some(encoding);
                                    menu = menu.item(item(
                                        encoding.label(),
                                        !selected,
                                        selected,
                                        &editor,
                                        move |editor, _, cx| {
                                            editor.convert_file_encoding(
                                                file.clone(),
                                                encoding,
                                                cx,
                                            );
                                        },
                                    ));
                                }
                            }
                            menu
                        });
                        menu = menu.item(PopupMenuItem::submenu("转换编码并保存", convert));
                    }
                    menu
                }),
        )
    }
}

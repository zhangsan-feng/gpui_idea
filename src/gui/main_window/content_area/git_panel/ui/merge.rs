use super::*;
use crate::domain::git::{GitAction, GitDataContextSnapshot, GitMergeAction};
use gpui_kit::component::{
    Disableable, WindowExt as _,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenu},
};
use std::path::PathBuf;

impl GitPanel {
    pub(super) fn git_merge_selector(
        &self,
        snapshot: &GitDataContextSnapshot,
        disabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = cx.weak_entity();
        let repository = snapshot.root.clone();
        let target = snapshot.branch.clone();
        let sources: Vec<_> = snapshot
            .branches
            .iter()
            .filter(|branch| **branch != target)
            .cloned()
            .collect();
        Button::new("git-merge-branch")
            .small()
            .label("合并分支…")
            .icon(IconName::ChevronDown)
            .disabled(disabled || snapshot.is_detached || sources.is_empty())
            .dropdown_menu(move |menu, _, _| {
                sources
                    .iter()
                    .fold(menu.label(format!("合并到 {target}")), |menu, source| {
                        let source = source.clone();
                        let target = target.clone();
                        let repository = repository.clone();
                        menu.item(crate::component::menu::item(
                            source.clone(),
                            true,
                            false,
                            &view,
                            move |this, window, cx| {
                                this.confirm_git_merge(
                                    "合并分支",
                                    format!("将 {source} 合并到当前分支 {target}？"),
                                    "合并",
                                    GitAction::Merge {
                                        repository: repository.clone(),
                                        action: GitMergeAction::Start {
                                            source: source.clone(),
                                            target: target.clone(),
                                        },
                                    },
                                    window,
                                    cx,
                                );
                            },
                        ))
                    })
            })
    }

    pub(super) fn git_merge_controls(
        &self,
        snapshot: &GitDataContextSnapshot,
        unavailable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let conflicts = snapshot
            .changes
            .iter()
            .filter(|file| file.is_conflicted())
            .count();
        let complete_repository = snapshot.root.clone();
        let abort_repository = snapshot.root.clone();
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(crate::component::appearance::border(BORDER))
            .child(div().flex_1().child(if conflicts > 0 {
                format!(
                    "还有 {conflicts} 个冲突文件。编辑并保存后，在「变更」列表右键标记为已解决。"
                )
            } else {
                "合并待提交。点击「完成合并」创建合并提交。".into()
            }))
            .child(
                Button::new("git-complete-merge")
                    .small()
                    .primary()
                    .label("完成合并")
                    .disabled(unavailable || conflicts > 0)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.git_action(
                            GitAction::Merge {
                                repository: complete_repository.clone(),
                                action: GitMergeAction::Complete,
                            },
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("git-abort-merge")
                    .small()
                    .label("中止合并…")
                    .disabled(unavailable)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_git_merge(
                            "中止合并",
                            "中止合并会丢弃本次合并及其冲突处理，恢复到合并前的状态。".into(),
                            "中止合并",
                            GitAction::Merge {
                                repository: abort_repository.clone(),
                                action: GitMergeAction::Abort,
                            },
                            window,
                            cx,
                        );
                    })),
            )
    }

    pub(super) fn git_merge_file_menu(
        &self,
        repository: PathBuf,
        path: PathBuf,
        enabled: bool,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let view = cx.weak_entity();
        move |menu, _, _| {
            let repository = repository.clone();
            let path = path.clone();
            let file = ProjectFile::for_path(&repository.join(&path));
            crate::component::menu::context_menu(menu)
                .item(crate::component::menu::item(
                    "在编辑器中打开",
                    enabled,
                    false,
                    &view,
                    move |this, _, _| {
                        use crate::event_bus::gui_event::GuiEvent;
                        use crate::gui::main_window::content_area::editor::Event;
                        this.send(GuiEvent::Editor(Event::SelectFile(file.clone())));
                    },
                ))
                .item(crate::component::menu::item(
                    "标记为已解决",
                    enabled,
                    false,
                    &view,
                    move |this, window, cx| {
                        this.git_action(
                            GitAction::Merge {
                                repository: repository.clone(),
                                action: GitMergeAction::Resolve(path.clone()),
                            },
                            window,
                            cx,
                        );
                    },
                ))
        }
    }

    fn confirm_git_merge(
        &self,
        title: &'static str,
        message: String,
        label: &'static str,
        action: GitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let view = cx.weak_entity();
        let abort = matches!(
            &action,
            GitAction::Merge {
                action: GitMergeAction::Abort,
                ..
            }
        );
        window.open_dialog(cx, move |dialog, _, _| {
            let action = action.clone();
            let view = view.clone();
            let confirm = Button::new("git-merge-confirm").label(label);
            let confirm = if abort {
                confirm.danger()
            } else {
                confirm.primary()
            };
            dialog
                .title(title)
                .w(px(420.))
                .child(div().child(message.clone()))
                .footer(
                    h_flex()
                        .gap_2()
                        .child(Button::new("git-merge-cancel").label("取消").on_click(
                            |_, window, cx| {
                                window.close_dialog(cx);
                            },
                        ))
                        .child(confirm.on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = view
                                .update(cx, |this, cx| this.git_action(action.clone(), window, cx));
                        })),
                )
        });
    }
}

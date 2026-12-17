use super::GitPanel;
use crate::application::{APPLICATION, lifecycle::run_application};
use crate::domain::git::{GitAction, GitMergeAction};
use gpui_kit::{Context, Window};
use std::path::PathBuf;

impl GitPanel {
    pub(super) fn show_git_create_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.git_busy
            || self.state.git_loading
            || self.state.git_details_loading
            || self.state.git_create_window_opening
        {
            return;
        }
        if let Some(handle) = self.state.git_create_window {
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        self.state.git_create_window_opening = true;
        let opening = crate::gui::git_create_window::open(window, cx);
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |this, cx| {
                this.state.git_create_window_opening = false;
                match result {
                    Ok(handle) => this.state.git_create_window = Some(handle),
                    Err(error) => {
                        tracing::warn!(%error, "Git creation window failed to open");
                        this.state.git_feedback =
                            Some((false, format!("无法打开创建窗口：{error:#}")));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
    pub(super) fn set_git_history(&mut self, history: bool, cx: &mut Context<Self>) {
        if self.state.git_busy {
            return;
        }
        self.state.git_history_selected = history;
        self.state.git_diff_request += 1;
        self.state.git_diff_key.clear();
        self.state.git_diff_loading = false;
        if history {
            let snapshot = crate::data_context::DATA_CONTEXT.project.git();
            let commit = snapshot
                .commits
                .iter()
                .find(|commit| self.state.selected_git_commit.as_ref() == Some(&commit.hash))
                .or_else(|| snapshot.commits.first());
            if let Some(commit) = commit {
                self.select_git_commit(commit.hash.clone(), cx);
            } else {
                self.state.selected_git_commit = None;
                self.state.git_details_loading = false;
            }
        }
        cx.notify();
    }

    pub(in crate::gui::main_window::content_area) fn git_action(
        &mut self,
        action: GitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.git_busy || self.state.git_loading || self.state.git_details_loading {
            return;
        }
        let committed = matches!(action, GitAction::Commit { .. });
        let pushed = matches!(action, GitAction::Push);
        let started_merge = matches!(
            action,
            GitAction::Merge {
                action: GitMergeAction::Start { .. },
                ..
            }
        );
        let show_result = committed || pushed;
        self.state.git_busy = true;
        self.state.git_commit_running = show_result;
        self.state.git_feedback = None;
        if show_result {
            self.state.git_result_is_push = pushed;
            self.state.git_commit_result = None;
            self.state.git_show_commit_result = true;
            self.state.git_commit_result_scroll = gpui_kit::UniformListScrollHandle::new();
        }
        self.state.git_diff_request += 1;
        self.state.git_diff_key.clear();
        self.state.git_diff_loading = false;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result =
                run_application(async move { APPLICATION.project.git_action(action).await }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.state.git_busy = false;
                this.state.git_commit_running = false;
                let feedback = match result {
                    Ok(message) => {
                        if committed {
                            this.state
                                .git_summary
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            this.state
                                .git_message
                                .update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        (
                            true,
                            if message.is_empty() {
                                "操作完成".into()
                            } else {
                                message
                            },
                        )
                    }
                    Err(error) => {
                        let message = format!("{error:#}");
                        this.send(crate::event_bus::gui_event::GuiEvent::BottomSidebar(
                            crate::gui::main_window::bottom_sidebar::Event::Notice(Some(format!(
                                "Git 操作失败：{message}"
                            ))),
                        ));
                        (false, message)
                    }
                };
                tracing::info!(
                    committed,
                    success = feedback.0,
                    output_lines = feedback.1.lines().count(),
                    "Git operation result received for display"
                );
                if show_result {
                    this.state.git_commit_result = Some(feedback);
                    this.state.git_show_commit_result = true;
                } else {
                    this.state.git_feedback = Some(feedback);
                }
                if started_merge
                    && crate::data_context::DATA_CONTEXT
                        .project
                        .git()
                        .merge_in_progress
                {
                    this.state.git_show_commit_result = false;
                    this.set_git_history(false, cx);
                } else if this.state.git_history_selected {
                    this.set_git_history(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn select_git_diff(
        &mut self,
        path: PathBuf,
        staged: bool,
        commit: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.state.git_busy {
            return;
        }
        let key = format!(
            "{}:{}:{}",
            commit.as_deref().unwrap_or("worktree"),
            staged,
            path.display()
        );
        self.state.git_diff_title = format!(
            "{} · {}",
            path.display(),
            commit
                .as_deref()
                .map(|hash| &hash[..8])
                .unwrap_or(if staged { "已暂存" } else { "工作区" })
        );
        self.state.git_diff_key = key.clone();
        self.state.git_diff_loading = true;
        self.state.git_diff_request += 1;
        let request = self.state.git_diff_request;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = run_application(async move {
                APPLICATION
                    .project
                    .git_diff(key, path, staged, commit)
                    .await
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                if request != this.state.git_diff_request {
                    return;
                }
                this.state.git_diff_loading = false;
                if let Err(error) = result {
                    tracing::warn!(%error, "Git diff failed");
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::gui::main_window::content_area) fn refresh_git(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if !crate::data_context::DATA_CONTEXT.has_project() {
            return;
        }
        if self.state.git_loading || self.state.git_busy {
            return;
        }
        self.state.git_loading = true;
        self.state.git_diff_request += 1;
        self.state.git_diff_key.clear();
        self.state.git_diff_loading = false;
        cx.spawn(async move |this, cx| {
            let result = run_application(async { APPLICATION.project.git_status().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.state.git_loading = false;
                if let Err(error) = result {
                    tracing::warn!(%error,"Git status failed");
                }
                if this.state.git_history_selected {
                    this.set_git_history(true, cx);
                }
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::BottomPanel,
                    crate::event_bus::refresh_gui::GuiComponent::LeftSidebar,
                    crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                ]);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn select_git_commit(&mut self, hash: String, cx: &mut Context<Self>) {
        if self.state.git_busy {
            return;
        }
        self.state.git_diff_request += 1;
        self.state.git_diff_key.clear();
        self.state.git_diff_loading = false;
        self.state
            .git_history_files_scroll
            .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
        self.state.selected_git_commit = Some(hash.clone());
        self.state.git_details_loading = true;
        crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
            crate::event_bus::refresh_gui::GuiComponent::BottomPanel,
            crate::event_bus::refresh_gui::GuiComponent::LeftSidebar,
            crate::event_bus::refresh_gui::GuiComponent::WindowBar,
        ]);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let requested = hash.clone();
            let result =
                run_application(async move { APPLICATION.project.git_details(hash).await }).await;
            let _ = this.update(cx, |this, cx| {
                if this.state.selected_git_commit.as_ref() == Some(&requested) {
                    this.state.git_details_loading = false;
                    if result.is_ok() && this.state.git_history_selected {
                        let details = crate::data_context::DATA_CONTEXT
                            .project
                            .git_details(&requested);
                        if let Some(file) = details.files.first() {
                            this.select_git_diff(
                                file.path.clone(),
                                false,
                                Some(requested.clone()),
                                cx,
                            );
                        }
                    }
                }
                if let Err(error) = result {
                    tracing::warn!(%error,"Git commit details failed");
                }
                crate::event_bus::EVENT_BUS.refresh_gui.notify(&[
                    crate::event_bus::refresh_gui::GuiComponent::BottomPanel,
                    crate::event_bus::refresh_gui::GuiComponent::LeftSidebar,
                    crate::event_bus::refresh_gui::GuiComponent::WindowBar,
                ]);
                cx.notify();
            });
        })
        .detach();
    }
}

mod completion;
mod core;
mod json_tag;
mod package;
mod run;

pub(in crate::infrastructure::language_server) use json_tag::completions as json_tag_completions;

use super::Language;
pub(super) const LANGUAGE: Language = Language {
    family: "go",
    key: "gopls",
    language: "Go",
    name: "gopls",
    managed_name: "gopls",
    managed_languages: "Go",
    markers: &["go.work", "go.mod"],
    sections: &["gopls"],
    prepare: core::prepare,
    install: core::install,
    download: None,
    configuration: core::configuration,
    initialization_options: core::initialization_options,
    native_version: Some("version"),
    detect_workspace: core::detect_workspace,
    file_run: Some(run::SUPPORT),
    file_extensions: &["go"],
    code_package: Some(package::SUPPORT),
    completion: completion::SUPPORT,
};

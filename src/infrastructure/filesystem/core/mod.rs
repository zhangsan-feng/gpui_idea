mod batch;
mod blocks;
pub(super) use batch::validate_entry_batch;
mod directory;
mod entries;
mod file;
pub(in crate::infrastructure) use entries::remove_entry;
pub(super) use entries::{copy_destination, copy_entry, reveal_entry};
mod lines;
pub(super) mod path;

pub(super) use blocks::{modify_blocks, write_changed_block};
pub(super) use directory::{create_directory, remove_directory};
pub(super) use file::{
    create_file, create_temporary_file, metadata, read_file, remove_file, rename, set_readonly,
    write_file,
};
pub(super) use lines::modify_lines;

mod task;
pub(super) use task::run;
mod content_replace;
mod content_search;
mod search;
pub(super) use content_replace::replace_content;
pub(super) use content_search::search_content;
pub(super) use search::search_files;
mod run_arguments;
pub(in crate::infrastructure) mod run_configuration;
pub(super) use run_arguments::prepare_run_command;
pub(super) use run_configuration::resolve as run_configuration;
pub(super) use run_configuration::{
    resolve_file as file_run_configuration, runnable as file_runnable,
};

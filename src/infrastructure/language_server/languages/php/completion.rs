use super::super::CompletionSupport;

pub(super) const SUPPORT: Option<CompletionSupport> = Some(CompletionSupport {
    supplement: None,
    auto_trigger: Some(auto_trigger),
});

fn auto_trigger(line_before: &str) -> bool {
    line_before.ends_with("::") || line_before.ends_with("->")
}

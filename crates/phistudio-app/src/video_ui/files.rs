pub(super) fn movie_name(name: &str) -> String {
    let name = name.trim().strip_suffix(".mp4").unwrap_or(name.trim());
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c))
        .take(120)
        .collect();
    format!(
        "{}.mp4",
        if clean.trim().is_empty() {
            "chart"
        } else {
            clean.trim()
        }
    )
}

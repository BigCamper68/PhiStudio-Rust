pub(super) fn movie_name(name: &str) -> String {
    let name = name.trim();
    let name = name
        .rsplit_once('.')
        .filter(|(_, ext)| ext.eq_ignore_ascii_case("mp4"))
        .map_or(name, |(stem, _)| stem);
    let mut clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !"/\\:*?\"<>|".contains(*c))
        .take(120)
        .collect();
    // Leave room for the extension on filesystems with 255-byte components.
    if let Some((end, _)) = clean.char_indices().find(|(i, c)| i + c.len_utf8() > 251) {
        clean.truncate(end);
    }
    format!(
        "{}.mp4",
        if clean.trim().is_empty() {
            "chart"
        } else {
            clean.trim()
        }
    )
}

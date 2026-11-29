use bytes::Bytes;
use xmedia_formats::common::xml_escape_clean as xml_escape;

use crate::application::ports::CoverPayload;

fn split_cover_lines(title: &str, max_units_per_line: usize, max_lines: usize) -> Vec<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return vec!["Untitled".to_string()];
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let mut lines = Vec::with_capacity(max_lines);
    let mut current = String::new();
    let mut units = 0usize;

    for (idx, &ch) in chars.iter().enumerate() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if units + w > max_units_per_line && !current.is_empty() {
            if lines.len() + 1 == max_lines {
                if idx < chars.len() {
                    current.push('…');
                }
                lines.push(xml_escape(&current));
                return lines;
            }
            lines.push(xml_escape(&current));
            current.clear();
            units = 0;
        }
        current.push(ch);
        units += w;
    }

    if !current.is_empty() && lines.len() < max_lines {
        lines.push(xml_escape(&current));
    }
    lines
}

pub fn generate_placeholder_svg_cover(
    title: &str,
    author: Option<&str>,
    badge: &str,
) -> CoverPayload {
    let hash = title.bytes().fold(5381u32, |acc, b| {
        acc.wrapping_mul(33).wrapping_add(u32::from(b))
    });
    // Soft MD3 tonal book-cloth palettes: (cover_bg, spine_shade, primary_fg, muted_fg)
    let palettes = [
        ("#243044", "#1b2536", "#e4ecfa", "#9bb0d1"),
        ("#2c283e", "#221e31", "#ece6fa", "#b1a5d1"),
        ("#213635", "#192928", "#dff2ef", "#94bdb8"),
        ("#3a2c27", "#2d211d", "#f5e8e2", "#c8ab9e"),
        ("#2b3428", "#20281e", "#e6f0e2", "#a5bd9d"),
        ("#332b38", "#27202b", "#f0e7f5", "#bba8c7"),
    ];
    let (bg, spine, fg, muted) = palettes[(hash as usize) % palettes.len()];

    let visual_units: usize = title
        .trim()
        .chars()
        .map(|c| if c.is_ascii() { 1 } else { 2 })
        .sum();
    let (font_size, line_step, max_units) = if visual_units <= 12 {
        (40, 52, 12)
    } else {
        (32, 44, 15)
    };

    let lines = split_cover_lines(title, max_units, 3);
    let l1 = lines.first().map(String::as_str).unwrap_or("Untitled");
    let l2 = lines.get(1).map(String::as_str).unwrap_or("");
    let l3 = lines.get(2).map(String::as_str).unwrap_or("");

    let y1 = 152;
    let y2 = y1 + line_step;
    let y3 = y2 + line_step;

    let clean_author = author
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(xml_escape);
    let author_node = if let Some(author_text) = clean_author {
        format!(
            r#"  <text x="48" y="454" font-family="system-ui, -apple-system, sans-serif" font-size="19" font-weight="500" fill="{muted}">{author_text}</text>"#
        )
    } else {
        String::new()
    };

    let badge_text = xml_escape(badge.trim());

    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 360 540" width="360" height="540">
  <rect width="360" height="540" fill="{bg}"/>
  <rect width="22" height="540" fill="{spine}"/>
  <line x1="22.5" y1="0" x2="22.5" y2="540" stroke="#ffffff" stroke-opacity="0.07" stroke-width="1"/>
  <rect x="44" y="44" width="284" height="452" rx="8" fill="none" stroke="{muted}" stroke-opacity="0.16" stroke-width="1.25"/>
  <text x="48" y="{y1}" font-family="system-ui, -apple-system, sans-serif" font-size="{font_size}" font-weight="600" fill="{fg}">{l1}</text>
  <text x="48" y="{y2}" font-family="system-ui, -apple-system, sans-serif" font-size="{font_size}" font-weight="600" fill="{fg}">{l2}</text>
  <text x="48" y="{y3}" font-family="system-ui, -apple-system, sans-serif" font-size="{font_size}" font-weight="600" fill="{fg}">{l3}</text>
{author_node}
  <text x="48" y="486" font-family="system-ui, -apple-system, sans-serif" font-size="15" font-weight="600" letter-spacing="1.5" fill="{muted}" opacity="0.72">{badge_text}</text>
</svg>"##
    );

    CoverPayload::trusted_generated_svg(Bytes::from(svg.into_bytes()))
}

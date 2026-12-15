//! The parts of `node:path` (POSIX) that packages run on request paths and file names:
//! `normalize`, `join`, `resolve`, `dirname`, `extname`. Ports of Node's own code, so
//! `..`, `.`, repeated and trailing slashes come out as in Node; `tests/serve_static.rs`
//! compares them with a real Node.js process.

/// `path.normalize(path)`
pub fn normalize(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    let absolute = path.starts_with('/');
    let trailing = path.ends_with('/');
    let mut out = normalize_string(path, !absolute);
    if out.is_empty() {
        if absolute {
            return "/".to_owned();
        }
        return if trailing { "./" } else { "." }.to_owned();
    }
    if trailing {
        out.push('/');
    }
    if absolute { format!("/{out}") } else { out }
}

/// `path.join(...parts)`
pub fn join(parts: &[&str]) -> String {
    let joined: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if joined.is_empty() {
        return ".".to_owned();
    }
    normalize(&joined.join("/"))
}

/// `path.resolve(...parts)` with `cwd` as `process.cwd()`.
pub fn resolve(cwd: &str, parts: &[&str]) -> String {
    let mut resolved = String::new();
    let mut absolute = false;
    for part in parts.iter().rev().copied().chain(std::iter::once(cwd)) {
        if part.is_empty() {
            continue;
        }
        resolved = if resolved.is_empty() {
            part.to_owned()
        } else {
            format!("{part}/{resolved}")
        };
        if part.starts_with('/') {
            absolute = true;
            break;
        }
    }
    let normalized = normalize_string(&resolved, !absolute);
    if absolute {
        format!("/{normalized}")
    } else if normalized.is_empty() {
        ".".to_owned()
    } else {
        normalized
    }
}

/// `path.dirname(path)`
pub fn dirname(path: &str) -> String {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return ".".to_owned();
    }
    let absolute = bytes[0] == b'/';
    let mut end = None;
    let mut matched_slash = true;
    for i in (1..bytes.len()).rev() {
        if bytes[i] == b'/' {
            if !matched_slash {
                end = Some(i);
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    match end {
        None if absolute => "/".to_owned(),
        None => ".".to_owned(),
        Some(1) if absolute => "//".to_owned(),
        Some(end) => path[..end].to_owned(),
    }
}

/// `path.extname(path)`: the last `.` of the last segment and what follows, unless the
/// segment starts with its only dot (`.profile`) or is `..`.
pub fn extname(path: &str) -> &str {
    let bytes = path.as_bytes();
    let mut start_dot: Option<usize> = None;
    let mut start_part = 0;
    let mut end: Option<usize> = None;
    let mut matched_slash = true;
    // 0: no dot seen yet before `start_dot`; 1: a dot right before; -1: other text.
    let mut pre_dot_state = 0i8;
    for i in (0..bytes.len()).rev() {
        let code = bytes[i];
        if code == b'/' {
            if !matched_slash {
                start_part = i + 1;
                break;
            }
            continue;
        }
        if end.is_none() {
            matched_slash = false;
            end = Some(i + 1);
        }
        if code == b'.' {
            if start_dot.is_none() {
                start_dot = Some(i);
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot.is_some() {
            pre_dot_state = -1;
        }
    }
    let (Some(start_dot), Some(end)) = (start_dot, end) else {
        return "";
    };
    if pre_dot_state == 0
        || (pre_dot_state == 1 && start_dot == end - 1 && start_dot == start_part + 1)
    {
        return "";
    }
    &path[start_dot..end]
}

/// `path.basename(path, suffix)`, on UTF-16 code units as Node compares them.
pub fn basename(path: &str, suffix: Option<&str>) -> String {
    let path: Vec<u16> = path.encode_utf16().collect();
    let slash = u16::from(b'/');
    let mut start = 0usize;
    let mut end: isize = -1;
    let mut matched_slash = true;
    if let Some(suffix) = suffix {
        let suffix: Vec<u16> = suffix.encode_utf16().collect();
        if !suffix.is_empty() && suffix.len() <= path.len() {
            if suffix == path {
                return String::new();
            }
            let mut ext_idx = suffix.len() as isize - 1;
            let mut first_non_slash_end: isize = -1;
            for i in (0..path.len()).rev() {
                let code = path[i];
                if code == slash {
                    if !matched_slash {
                        start = i + 1;
                        break;
                    }
                } else {
                    if first_non_slash_end == -1 {
                        matched_slash = false;
                        first_non_slash_end = i as isize + 1;
                    }
                    if ext_idx >= 0 {
                        if code == suffix[ext_idx as usize] {
                            ext_idx -= 1;
                            if ext_idx == -1 {
                                end = i as isize;
                            }
                        } else {
                            ext_idx = -1;
                            end = first_non_slash_end;
                        }
                    }
                }
            }
            if start as isize == end {
                end = first_non_slash_end;
            } else if end == -1 {
                end = path.len() as isize;
            }
            return units(&path, start, end);
        }
    }
    for i in (0..path.len()).rev() {
        if path[i] == slash {
            if !matched_slash {
                start = i + 1;
                break;
            }
        } else if end == -1 {
            matched_slash = false;
            end = i as isize + 1;
        }
    }
    if end == -1 {
        return String::new();
    }
    units(&path, start, end)
}

/// `path.slice(start, end)` of code units (`end < start` is empty).
fn units(path: &[u16], start: usize, end: isize) -> String {
    let end = end.max(0) as usize;
    if end <= start {
        return String::new();
    }
    String::from_utf16_lossy(&path[start..end])
}

/// `path.relative(from, to)` with `cwd` as `process.cwd()`.
pub fn relative(cwd: &str, from: &str, to: &str) -> String {
    if from == to {
        return String::new();
    }
    let from: Vec<u16> = resolve(cwd, &[from]).encode_utf16().collect();
    let to: Vec<u16> = resolve(cwd, &[to]).encode_utf16().collect();
    if from == to {
        return String::new();
    }
    let slash = u16::from(b'/');
    let from_start = 1;
    let from_end = from.len();
    let from_len = from_end - from_start;
    let to_start = 1;
    let to_len = to.len() - to_start;
    let length = from_len.min(to_len);
    let mut last_common_sep: isize = -1;
    let mut i = 0;
    while i < length {
        let from_code = from[from_start + i];
        if from_code != to[to_start + i] {
            break;
        } else if from_code == slash {
            last_common_sep = i as isize;
        }
        i += 1;
    }
    if i == length {
        if to_len > length {
            if to[to_start + i] == slash {
                return String::from_utf16_lossy(&to[to_start + i + 1..]);
            }
            if i == 0 {
                return String::from_utf16_lossy(&to[to_start + i..]);
            }
        } else if from_len > length {
            if from[from_start + i] == slash {
                last_common_sep = i as isize;
            } else if i == 0 {
                last_common_sep = 0;
            }
        }
    }
    let mut out = String::new();
    let mut i = (from_start as isize + last_common_sep + 1) as usize;
    while i <= from_end {
        if i == from_end || from[i] == slash {
            out.push_str(if out.is_empty() { ".." } else { "/.." });
        }
        i += 1;
    }
    let rest = (to_start as isize + last_common_sep) as usize;
    out.push_str(&String::from_utf16_lossy(&to[rest..]));
    out
}

/// `normalizeString(path, allowAboveRoot, '/')` of Node's `path` module.
fn normalize_string(path: &str, allow_above_root: bool) -> String {
    let bytes = path.as_bytes();
    let mut res = String::new();
    let mut last_segment_length = 0usize;
    let mut last_slash: isize = -1;
    let mut dots: i32 = 0;
    let mut code = 0u8;
    let mut i = 0usize;
    while i <= bytes.len() {
        if i < bytes.len() {
            code = bytes[i];
        } else if code == b'/' {
            break;
        } else {
            code = b'/';
        }
        if code == b'/' {
            if last_slash == i as isize - 1 || dots == 1 {
                // A repeated slash or a `.` segment.
            } else if dots == 2 {
                let parent_is_dots =
                    res.len() >= 2 && last_segment_length == 2 && res.ends_with("..");
                if !parent_is_dots {
                    if res.len() > 2 {
                        match res.rfind('/') {
                            None => {
                                res.clear();
                                last_segment_length = 0;
                            }
                            Some(index) => {
                                res.truncate(index);
                                last_segment_length = match res.rfind('/') {
                                    Some(slash) => res.len() - 1 - slash,
                                    None => res.len(),
                                };
                            }
                        }
                        last_slash = i as isize;
                        dots = 0;
                        i += 1;
                        continue;
                    } else if !res.is_empty() {
                        res.clear();
                        last_segment_length = 0;
                        last_slash = i as isize;
                        dots = 0;
                        i += 1;
                        continue;
                    }
                }
                if allow_above_root {
                    res.push_str(if res.is_empty() { ".." } else { "/.." });
                    last_segment_length = 2;
                }
            } else {
                let segment = &path[(last_slash + 1) as usize..i];
                if !res.is_empty() {
                    res.push('/');
                }
                res.push_str(segment);
                last_segment_length = (i as isize - last_slash - 1) as usize;
            }
            last_slash = i as isize;
            dots = 0;
        } else if code == b'.' && dots != -1 {
            dots += 1;
        } else {
            dots = -1;
        }
        i += 1;
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_like_node() {
        assert_eq!(normalize("./index.html"), "index.html");
        assert_eq!(normalize(".///"), "./");
        assert_eq!(normalize("./../x"), "../x");
        assert_eq!(normalize("/a/b/../../.."), "/");
        assert_eq!(normalize("a/./b//c/"), "a/b/c/");
        assert_eq!(normalize("/root/./sub/"), "/root/sub/");
        assert_eq!(normalize(""), ".");
        assert_eq!(normalize("../../a"), "../../a");
    }

    #[test]
    fn join_resolve_dirname_extname() {
        assert_eq!(join(&["/srv/app/dist", "..", "client"]), "/srv/app/client");
        assert_eq!(join(&["/root", "index.html"]), "/root/index.html");
        assert_eq!(join(&["", ""]), ".");
        assert_eq!(resolve("/cwd", &["client"]), "/cwd/client");
        assert_eq!(resolve("/cwd", &["/abs/./x/"]), "/abs/x");
        assert_eq!(resolve("/", &[".."]), "/");
        assert_eq!(dirname("/root/index.html"), "/root");
        assert_eq!(dirname("/index.html"), "/");
        assert_eq!(dirname("client"), ".");
        assert_eq!(extname("/a/index.html"), ".html");
        assert_eq!(extname("/a/.profile"), "");
        assert_eq!(extname("/a/file."), ".");
        assert_eq!(extname("/a.b/file"), "");
        assert_eq!(extname("/a/..."), ".");
        assert_eq!(extname("/a/.."), "");
        assert_eq!(extname("x.tar.gz"), ".gz");
    }
}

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

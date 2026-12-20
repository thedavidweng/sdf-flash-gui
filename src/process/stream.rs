use std::io::{BufRead, BufReader};

/// Stream a pipe line by line, lossy-decoding invalid UTF-8 instead of
/// stopping at it — a single binary line must not truncate backend output.
pub fn for_each_lossy_line_ref(reader: impl std::io::Read, mut on_line: impl FnMut(&str)) {
    let mut reader = BufReader::new(reader);
    let mut pending = Vec::new();
    loop {
        let consume_len = {
            let chunk = match reader.fill_buf() {
                Ok([]) => {
                    if !pending.is_empty() {
                        let line = String::from_utf8_lossy(&pending);
                        on_line(&line);
                    }
                    break;
                }
                Ok(chunk) => chunk,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };

            let newline = chunk.iter().position(|b| *b == b'\n');
            let take = newline.unwrap_or(chunk.len());
            let line_len = take;

            if newline.is_some() {
                if pending.is_empty() {
                    let strip_cr = line_len > 0 && chunk[line_len - 1] == b'\r';
                    let end = line_len - usize::from(strip_cr);
                    let line = String::from_utf8_lossy(&chunk[..end]);
                    on_line(&line);
                } else {
                    pending.extend_from_slice(&chunk[..line_len]);
                    if pending.last() == Some(&b'\r') {
                        pending.pop();
                    }
                    let line = String::from_utf8_lossy(&pending);
                    on_line(&line);
                    pending.clear();
                }
                take + 1
            } else {
                pending.extend_from_slice(&chunk[..line_len]);
                take
            }
        };
        reader.consume(consume_len);
    }
}

/// Owned-line adapter over the borrowed-line streaming fast path.
pub fn for_each_lossy_line(reader: impl std::io::Read, mut on_line: impl FnMut(String)) {
    for_each_lossy_line_ref(reader, |line| on_line(line.to_string()));
}

pub(super) fn collect_lossy_lines(reader: impl std::io::Read) -> String {
    let mut collected = String::new();
    let mut first_line = true;
    for_each_lossy_line_ref(reader, |line| {
        if first_line {
            first_line = false;
        } else {
            collected.push('\n');
        }
        collected.push_str(line);
    });
    collected
}

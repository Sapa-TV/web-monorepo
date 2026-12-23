use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

const QUERY_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn push_pairs(out: &mut String, params: &[(&str, &str)]) {
    for (index, (key, value)) in params.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        out.extend(utf8_percent_encode(key, QUERY_ENCODE_SET));
        out.push('=');
        out.extend(utf8_percent_encode(value, QUERY_ENCODE_SET));
    }
}

pub(crate) fn encode_pairs(params: &[(&str, &str)]) -> String {
    let mut out = String::new();
    push_pairs(&mut out, params);
    out
}

pub(crate) fn append_query(base: &str, params: &[(&str, &str)]) -> String {
    if params.is_empty() {
        return base.to_string();
    }
    let mut out = String::with_capacity(base.len() + 1);
    out.push_str(base);
    out.push('?');
    push_pairs(&mut out, params);
    out
}

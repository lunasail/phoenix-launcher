//! Turns the text of a mod's page into plain pieces the window can draw. Nothing in it is ever run as a web page.
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use shared::craft::{Block, Run};

const MOST: usize = 160;

fn entities(t: &str) -> String {
    t.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'")
}
/// The words between HTML tags. Many pages are written half in HTML.
fn strip(t: &str) -> String {
    let (mut out, mut tag) = (String::new(), false);
    for c in t.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Letters written as numbers or names, such as &#8217; and &rsquo;.
fn letters(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|c| c.1 == ';').map(|c| c.0);
        let c = end.and_then(|e| match &rest[1..e] {
            "nbsp" => Some(' '), "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            "rsquo" | "lsquo" => Some('\''), "rdquo" | "ldquo" => Some('"'), "ndash" | "mdash" => Some('-'), "hellip" => Some('…'), "bull" => Some('•'), "middot" => Some('·'), "copy" => Some('©'), "times" => Some('×'),
            n => n.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map(|h| u32::from_str_radix(h, 16).ok()).unwrap_or_else(|| n.parse().ok())).and_then(char::from_u32).filter(|c| !c.is_control()),
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}
fn percent(t: &str) -> String {
    let b = t.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(x)) => {
                out.push(x);
                i += 3;
            }
            (x, _) => {
                out.push(x);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn attr(tag: &str, name: &str) -> String {
    let low = tag.to_ascii_lowercase();
    let Some(i) = low.find(&format!(" {name}=")) else { return String::new() };
    let v = &tag[i + name.len() + 2..];
    let v = match v.chars().next() {
        Some(q @ ('"' | '\'')) => v[1..].split(q).next(),
        _ => v.split_whitespace().next(),
    };
    letters(v.unwrap_or(""))
}
/// The same for a page written in HTML, as on CurseForge.
pub fn html(t: &str) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    let (mut now, mut bold, mut link, mut code) = (Block { kind: "p".into(), ..Default::default() }, 0i32, String::new(), false);
    fn done(now: &mut Block, out: &mut Vec<Block>, kind: &str) {
        let b = std::mem::replace(now, Block { kind: kind.into(), ..Default::default() });
        if b.runs.iter().any(|r| !r.text.trim().is_empty()) {
            out.push(b)
        }
    }
    let mut rest = t;
    while !rest.is_empty() && out.len() < MOST {
        let i = rest.find('<').unwrap_or(rest.len());
        let word = letters(&rest[..i]);
        let word = if code { word } else {
            let mut w = word.split_whitespace().collect::<Vec<_>>().join(" ");
            let open = now.runs.last().is_some_and(|r| !r.text.ends_with([' ', '\n']));
            if word.starts_with(char::is_whitespace) && open { w.insert(0, ' ') }
            if word.ends_with(char::is_whitespace) && !w.is_empty() && !w.ends_with(' ') { w.push(' ') }
            w
        };
        if !word.is_empty() {
            now.runs.push(Run { text: word, bold: bold > 0, link: link.clone() });
        }
        rest = &rest[i..];
        if rest.is_empty() {
            break;
        }
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map(|e| &rest[e + 3..]).unwrap_or("");
            continue;
        }
        let Some(e) = rest.find('>') else { break };
        let tag = &rest[1..e];
        rest = &rest[e + 1..];
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/').collect::<String>().to_ascii_lowercase();
        match name.trim_end_matches('/') {
            n @ ("script" | "style" | "iframe" | "noscript") => {
                let end = format!("</{n}");
                let low = rest.to_ascii_lowercase();
                rest = low.find(&end).map(|i| &rest[i..]).unwrap_or("");
            }
            "h1" | "h2" => done(&mut now, &mut out, "h"),
            "h3" | "h4" | "h5" | "h6" => done(&mut now, &mut out, "h3"),
            "li" => done(&mut now, &mut out, "li"),
            "pre" => {
                done(&mut now, &mut out, "code");
                code = true;
            }
            "/pre" => {
                code = false;
                done(&mut now, &mut out, "p");
            }
            "br" if code => now.runs.push(Run { text: "\n".into(), ..Default::default() }),
            "br" | "hr" => {
                let k = now.kind.clone();
                done(&mut now, &mut out, if k == "li" { "p" } else { &k });
            }
            // a paragraph inside a list item is still that item
            "p" | "div" | "span" if now.kind == "li" && now.runs.is_empty() => {}
            "p" | "div" | "tr" | "ul" | "ol" | "table" | "blockquote" | "center" | "/p" | "/div" | "/tr" | "/ul" | "/ol" | "/li" | "/h1" | "/h2" | "/h3" | "/h4" | "/h5" | "/h6" | "/blockquote" | "/center" => done(&mut now, &mut out, "p"),
            "/td" | "/th" => now.runs.push(Run { text: "   ".into(), ..Default::default() }),
            "b" | "strong" => bold += 1,
            "/b" | "/strong" => bold = (bold - 1).max(0),
            "a" => {
                let h = attr(tag, "href");
                // links to other sites go through a page of CurseForge's own
                let h = h.split_once("remoteUrl=").map(|(_, u)| percent(&percent(u))).unwrap_or(h);
                link = if h.starts_with("https://") && !h.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') { h } else { String::new() };
            }
            "/a" => link.clear(),
            "img" => {
                let src = attr(tag, "src");
                // pictures from elsewhere would tell their owners who is looking
                if src.starts_with("https://media.forgecdn.net/") || src.starts_with("https://cdn.modrinth.com/") {
                    let k = now.kind.clone();
                    done(&mut now, &mut out, &k);
                    out.push(Block { kind: "img".into(), runs: vec![Run { link: src, ..Default::default() }] });
                }
            }
            _ => {}
        }
    }
    done(&mut now, &mut out, "p");
    out
}

pub fn blocks(t: &str) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    let mut now = Block::default();
    let mut html = String::new();
    let (mut bold, mut link, mut list, mut skip) = (0, String::new(), 0, 0);
    fn done(now: &mut Block, out: &mut Vec<Block>) {
        let b = std::mem::take(now);
        if b.runs.iter().any(|r| !r.text.trim().is_empty() || b.kind == "img") {
            out.push(b)
        }
    }
    let mut opt = Options::empty();
    opt.insert(Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    for e in Parser::new_ext(t, opt) {
        if out.len() >= MOST {
            break;
        }
        match e {
            Event::Start(Tag::Heading { level, .. }) => {
                done(&mut now, &mut out);
                now.kind = if level <= HeadingLevel::H2 { "h" } else { "h3" }.into();
            }
            Event::Start(Tag::Paragraph) if list == 0 => {
                done(&mut now, &mut out);
                now.kind = "p".into();
            }
            Event::Start(Tag::List(_)) => list += 1,
            Event::End(TagEnd::List(_)) => list -= 1,
            Event::Start(Tag::Item) => {
                done(&mut now, &mut out);
                now.kind = "li".into();
            }
            Event::Start(Tag::CodeBlock(_)) => {
                done(&mut now, &mut out);
                now.kind = "code".into();
            }
            Event::Start(Tag::TableRow | Tag::TableHead) => {
                done(&mut now, &mut out);
                now.kind = "p".into();
            }
            Event::End(TagEnd::TableCell) => now.runs.push(Run { text: "   ".into(), ..Default::default() }),
            Event::End(TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::Item | TagEnd::CodeBlock | TagEnd::TableRow | TagEnd::TableHead) => done(&mut now, &mut out),
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Link { dest_url, .. }) => link = if dest_url.starts_with("https://") { dest_url.to_string() } else { String::new() },
            Event::End(TagEnd::Link) => link.clear(),
            Event::Start(Tag::Image { dest_url, .. }) => {
                // pictures from elsewhere would tell their owners who is looking
                if dest_url.starts_with("https://cdn.modrinth.com/") {
                    let kind = std::mem::take(&mut now.kind);
                    done(&mut now, &mut out);
                    out.push(Block { kind: "img".into(), runs: vec![Run { link: dest_url.to_string(), ..Default::default() }] });
                    now.kind = kind;
                }
                skip += 1;
            }
            Event::End(TagEnd::Image) => skip -= 1,
            Event::Text(x) | Event::Code(x) if skip == 0 => {
                if now.kind.is_empty() {
                    now.kind = "p".into();
                }
                now.runs.push(Run { text: x.to_string(), bold: bold > 0, link: link.clone() });
            }
            Event::SoftBreak | Event::HardBreak => now.runs.push(Run { text: " ".into(), ..Default::default() }),
            // a tag can go over several lines, so the whole piece is read at once
            Event::Html(x) => html.push_str(&x),
            Event::End(TagEnd::HtmlBlock) => {
                done(&mut now, &mut out);
                let mut x = std::mem::take(&mut html);
                for end in ["</p>", "</h1>", "</h2>", "</h3>", "</li>", "<br>", "<br/>", "<br />", "</center>", "</div>"] {
                    x = x.replace(end, "\u{1}");
                }
                out.extend(x.split('\u{1}').map(|x| (x, strip(x))).filter(|(_, w)| !w.is_empty()).map(|(x, w)| Block { kind: if x.contains("<h") { "h" } else if x.contains("<li") { "li" } else { "p" }.into(), runs: vec![Run { text: w, ..Default::default() }] }));
            }
            _ => {}
        }
    }
    done(&mut now, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_in_html_become_text() {
        let l = html(r#"<h2>What&rsquo;s <em>this</em></h2><p>Some <strong>bold</strong>, a <a href="/linkout?remoteUrl=https%253a%252f%252fa.b%252fc">site</a> &#38; <a href="javascript:x">bad</a></p><script>alert("<p>1</p>")</script><ul><li><p>one</p></li><li>two</li></ul><p><img src="https://evil.example/a.png"><img src="https://media.forgecdn.net/a.png"></p>a &lt;b&gt; <x"#);
        assert_eq!(l.iter().map(|b| b.kind.as_str()).collect::<Vec<_>>(), ["h", "p", "li", "li", "img", "p"]);
        let words = |i: usize| l[i].runs.iter().map(|r| r.text.as_str()).collect::<String>();
        assert_eq!((words(0).as_str(), words(1).as_str(), words(2).as_str(), words(5).trim()), ("What's this", "Some bold, a site & bad", "one", "a <b>"));
        assert!(l[1].runs.iter().any(|r| r.link == "https://a.b/c") && l[1].runs.iter().all(|r| r.text != "bad" || r.link.is_empty()) && l[1].runs.iter().any(|r| r.bold && r.text == "bold"));
        for odd in ["<", "<a href=", "&", "&#xZ;é", "<img src='", "</pre></b></b><li>é<"] {
            html(odd);
        }
    }
    #[test]
    fn text_stays_text() {
        let l = blocks("# Hi\n\nSome **bold** [site](https://a.b) and [bad](javascript:x)\n\n- one\n- two\n\n<center><b>Mid</b> <script>alert(1)</script></center>\n\n![x](https://evil.example/a.png)\n![y](https://cdn.modrinth.com/data/a.png)");
        let kinds: Vec<&str> = l.iter().map(|b| b.kind.as_str()).collect();
        assert_eq!(kinds, ["h", "p", "li", "li", "p", "img"]);
        assert!(l[1].runs.iter().any(|r| r.bold && r.text == "bold") && l[1].runs.iter().any(|r| r.link == "https://a.b") && l[1].runs.iter().all(|r| !r.link.starts_with("java")));
        assert_eq!(l[5].runs[0].link, "https://cdn.modrinth.com/data/a.png");
        assert!(l.iter().flat_map(|b| &b.runs).all(|r| !r.text.contains('<') && !r.link.contains("evil")));
    }
}

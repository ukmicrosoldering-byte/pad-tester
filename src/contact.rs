//! Contact page: suggestion, donate-a-model and bug-report forms. Nothing is sent from the app itself:
//! each form fills in an email to the developer and opens it in Gmail, Outlook, Apple Mail or the default mail app.

pub const CONTACT_EMAIL: &str = "htt@ukmicrosoldering.co.uk";

#[derive(Default, Clone)]
pub struct ContactForm {
    /// 0 suggestion, 1 donate a model, 2 bug report
    pub kind: usize,
    pub name: String,
    pub email: String,
    pub title: String,
    pub body: String,
    pub steps: String,
    pub model: String,
    pub link: String,
    pub rights: bool,
    pub sysinfo: bool,
    pub sent_note: String,
}

impl ContactForm {
    pub fn new() -> Self { ContactForm { sysinfo: true, ..Default::default() } }
    pub fn valid(&self) -> Result<(), &'static str> {
        match self.kind {
            0 if self.body.trim().is_empty() => Err("Write your suggestion first."),
            1 if self.model.trim().is_empty() => Err("Say which controller the model is of."),
            1 if self.link.trim().is_empty() && self.body.trim().is_empty() => Err("Add a download link, or say in the notes that you'll attach the files."),
            1 if !self.rights => Err("Tick the box to confirm the model can be used."),
            2 if self.body.trim().is_empty() => Err("Describe what went wrong first."),
            _ => Ok(()),
        }
    }
    /// (subject, body)
    pub fn compose(&self, sysinfo: &str) -> (String, String) {
        let short = |s: &str, n: usize| { let t: String = s.trim().lines().next().unwrap_or("").chars().take(n).collect(); t };
        let mut b = String::new();
        let subject = match self.kind {
            0 => {
                let t = if self.title.trim().is_empty() { short(&self.body, 50) } else { short(&self.title, 60) };
                b += &format!("Suggestion\n\n{}\n", self.body.trim());
                format!("Pad Tester suggestion: {t}")
            }
            1 => {
                b += &format!("Model donation\n\nController: {}\n", self.model.trim());
                if !self.link.trim().is_empty() { b += &format!("Download link: {}\n", self.link.trim()); }
                if !self.body.trim().is_empty() { b += &format!("\nNotes:\n{}\n", self.body.trim()); }
                b += "\nI confirm I made this model, or its licence allows it to be used in Pad Tester.\n";
                format!("Pad Tester model donation: {}", short(&self.model, 60))
            }
            _ => {
                let t = if self.title.trim().is_empty() { short(&self.body, 50) } else { short(&self.title, 60) };
                b += &format!("Bug report\n\nWhat happened:\n{}\n", self.body.trim());
                if !self.steps.trim().is_empty() { b += &format!("\nSteps to make it happen:\n{}\n", self.steps.trim()); }
                if self.sysinfo { b += &format!("\nSystem details:\n{sysinfo}\n"); }
                format!("Pad Tester bug: {t}")
            }
        };
        let mut from = String::new();
        if !self.name.trim().is_empty() { from += &format!("Name: {}\n", self.name.trim()); }
        if !self.email.trim().is_empty() { from += &format!("Reply to: {}\n", self.email.trim()); }
        if !from.is_empty() { b += &format!("\n{from}"); }
        (subject, b)
    }
}

/// Percent-encode for a URL query value (RFC 3986 unreserved characters kept; line breaks as CRLF).
pub fn enc(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\n', "\r\n");
    let mut o = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o += &format!("%{b:02X}"),
        }
    }
    o
}

/// Web mail compose links are kept under about 6000 encoded characters (longer ones can be refused).
fn web_body(body: &str) -> String {
    let mut b = body.to_string();
    while enc(&b).len() > 6000 && b.len() > 100 {
        let mut cut = b.len() * 8 / 10; while !b.is_char_boundary(cut) { cut -= 1; }
        b.truncate(cut);
    }
    if b.len() < body.len() { b += "\n[... shortened: use Copy message in Pad Tester for the full text]"; }
    b
}
pub fn gmail_url(subject: &str, body: &str) -> String {
    let body = &web_body(body);
    format!("https://mail.google.com/mail/?view=cm&fs=1&to={}&su={}&body={}", enc(CONTACT_EMAIL), enc(subject), enc(body))
}
pub fn outlook_url(subject: &str, body: &str) -> String {
    let body = &web_body(body);
    format!("https://outlook.live.com/mail/0/deeplink/compose?to={}&subject={}&body={}", enc(CONTACT_EMAIL), enc(subject), enc(body))
}
/// mailto: links are limited to about 2000 characters by Windows, so very long bodies are cut with a note.
pub fn mailto_url(subject: &str, body: &str) -> String {
    let mut body = body.to_string();
    let mut u = format!("mailto:{CONTACT_EMAIL}?subject={}&body={}", enc(subject), enc(&body));
    while u.len() > 1900 && body.len() > 100 {
        let keep = body.len() * 8 / 10;
        let mut cut = keep; while !body.is_char_boundary(cut) { cut -= 1; }
        body.truncate(cut);
        body += "\n[... shortened: use Copy message in Pad Tester for the full text]";
        u = format!("mailto:{CONTACT_EMAIL}?subject={}&body={}", enc(subject), enc(&body));
    }
    u
}

/// Open the message in Apple Mail (macOS); elsewhere the default mail app.
pub fn open_mail_app(subject: &str, body: &str) {
    let u = mailto_url(subject, body);
    // Apple Mail first, as asked; if Mail is missing, `open` fails and the default mail app is used instead
    #[cfg(target_os = "macos")]
    {
        // waits on `open`, so off the UI thread
        std::thread::spawn(move || {
            let ok = std::process::Command::new("open").args(["-a", "Mail", &u]).status().map(|s| s.success()).unwrap_or(false);
            if !ok { let _ = std::process::Command::new("open").arg(&u).spawn(); }
        });
    }
    #[cfg(not(target_os = "macos"))]
    { crate::ui::open_link(&u); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodes_and_composes() {
        assert_eq!(enc("a b&c\n"), "a%20b%26c%0D%0A");
        let mut f = ContactForm::new();
        assert!(f.valid().is_err());
        f.body = "Add a Joy-Con tester".into();
        assert!(f.valid().is_ok());
        let (s, b) = f.compose("");
        assert!(s.starts_with("Pad Tester suggestion: Add a Joy-Con"));
        assert!(gmail_url(&s, &b).contains("to=htt%40ukmicrosoldering.co.uk"));
        f.body = "x".repeat(5000);
        assert!(mailto_url(&s, &f.body).len() <= 2000);
        let long = "é".repeat(4000);
        assert!(gmail_url(&s, &long).len() < 6500);
    }
}

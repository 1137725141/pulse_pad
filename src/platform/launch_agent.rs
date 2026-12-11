use crate::config::invalid;
use std::{io, path::Path};

pub(super) fn plist(exe: &Path) -> io::Result<String> {
    let path = exe
        .to_str()
        .filter(|p| exe.is_absolute() && !p.chars().any(char::is_control))
        .ok_or_else(|| invalid("LaunchAgent requires an absolute UTF-8 executable path"))?;
    let escaped = path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.pulsepad.app</string>
<key>ProgramArguments</key><array><string>{escaped}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plist_preserves_path_as_one_argument() {
        let s = plist(Path::new(
            "/Apps & Tools/PulsePad.app/Contents/MacOS/pulse_pad",
        ))
        .unwrap();
        assert!(s.contains("<array><string>/Apps &amp; Tools/PulsePad.app/Contents/MacOS/pulse_pad</string></array>"));
        assert!(s.contains("<key>RunAtLoad</key><true/>"));
        assert!(plist(Path::new("~/PulsePad.app")).is_err());
    }
}

//! Game log and crash report reading, with plain-language crash explanations.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Only the end of a log is read; the start of a long session rarely matters.
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LINES: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Warnings,
    Errors,
}

impl Filter {
    pub fn allows(self, level: Level) -> bool {
        match self {
            Filter::All => true,
            Filter::Warnings => matches!(level, Level::Warn | Level::Error),
            Filter::Errors => level == Level::Error,
        }
    }
}

pub struct Line {
    pub level: Level,
    pub text: String,
}

pub struct Report {
    pub name: String,
    pub text: String,
}

pub struct Finding {
    pub title: &'static str,
    pub explanation: String,
    /// The line of the log that led to this explanation.
    pub evidence: Option<String>,
}

// ----- Reading -------------------------------------------------------------

/// The last `MAX_BYTES` of a file as text. The second value is true when the
/// start was left out.
fn read_tail(path: &Path) -> Option<(String, bool)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let cut = len > MAX_BYTES;
    if cut {
        file.seek(SeekFrom::Start(len - MAX_BYTES)).ok()?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if cut {
        // Drop the partial first line.
        if let Some(at) = text.find('\n') {
            text.drain(..=at);
        }
    }
    Some((text, cut))
}

/// Level of a line such as `[21:30:45] [Render thread/WARN]: ...` or
/// `[21:30:45] [main/ERROR] [mod]: ...`.
fn level_of(line: &str) -> Option<Level> {
    let head: String = line.chars().take(90).collect();
    let tags = [
        ("/FATAL]", Level::Error),
        ("/ERROR]", Level::Error),
        ("/WARN]", Level::Warn),
        ("/INFO]", Level::Info),
        ("/DEBUG]", Level::Debug),
        ("/TRACE]", Level::Debug),
        ("[FATAL]", Level::Error),
        ("[ERROR]", Level::Error),
        ("[WARN]", Level::Warn),
        ("[INFO]", Level::Info),
        ("[DEBUG]", Level::Debug),
    ];
    tags.iter().find(|(tag, _)| head.contains(tag)).map(|(_, level)| *level)
}

/// Lines with their levels; lines without one (stack traces) take the level of
/// the line before them.
pub fn parse(text: &str) -> Vec<Line> {
    let mut level = Level::Info;
    let mut lines: Vec<Line> = text
        .lines()
        .map(|line| {
            if let Some(found) = level_of(line) {
                level = found;
            }
            Line { level, text: line.trim_end().to_string() }
        })
        .collect();
    if lines.len() > MAX_LINES {
        lines.drain(..lines.len() - MAX_LINES);
    }
    lines
}

/// `logs/latest.log`: its lines, and whether the start was left out.
pub fn load_log(instance: &Path) -> Option<(Vec<Line>, bool)> {
    let (text, cut) = read_tail(&instance.join("logs").join("latest.log"))?;
    Some((parse(&text), cut))
}

/// The newest file in `crash-reports`.
pub fn load_crash(instance: &Path) -> Option<Report> {
    let newest: PathBuf = fs::read_dir(instance.join("crash-reports"))
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("crash-") && name.ends_with(".txt")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?
        .path();
    let (text, _) = read_tail(&newest)?;
    Some(Report { name: newest.file_name()?.to_string_lossy().into_owned(), text })
}

/// The newest `hs_err_pid*.log`, which Java writes into the instance folder
/// when the JVM itself crashes. The cause is at the top, so the start is read.
pub fn load_jvm_crash(instance: &Path) -> Option<Report> {
    let newest = fs::read_dir(instance)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("hs_err_pid") && name.ends_with(".log")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?
        .path();
    let mut bytes = Vec::new();
    File::open(&newest).ok()?.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    // The memory map at the end can be very long.
    if let Some((end, _)) = text.match_indices('\n').nth(MAX_LINES - 1) {
        text.truncate(end);
    }
    Some(Report { name: newest.file_name()?.to_string_lossy().into_owned(), text })
}

/// Explains a JVM crash from the "Problematic frame" in its report.
pub fn diagnose_jvm(report: &str) -> Finding {
    if let Some(line) = first_line(report, "insufficient memory").or_else(|| first_line(report, "Native memory allocation")) {
        return finding(
            "Java ran out of system memory",
            "The computer had no memory left for Java. Close other programs, or lower the memory limit so the rest of the system has room.",
            Some(line),
        );
    }
    let frame = report
        .lines()
        .skip_while(|l| !l.contains("Problematic frame:"))
        .nth(1)
        .map(|l| l.trim_start_matches('#').trim())
        .filter(|l| !l.is_empty());
    let lower = frame.unwrap_or_default().to_lowercase();
    let has = |names: &[&str]| names.iter().any(|n| lower.contains(n));
    let explanation = if has(&["libgl", "_dri.so", "libgallium", "libvulkan", "libnvidia", "nvoglv", "atio6axx", "ig9icd", "igxelpicd"]) {
        "The crash happened inside the graphics driver. Update the system or driver, and try without shaders and rendering mods."
    } else if has(&["openal"]) {
        "The crash happened inside the audio library. Check the sound device, or try another audio output."
    } else if lower.starts_with("c ") {
        "The crash happened inside a native library, named in the line below. Remove or update the mod or overlay that uses it."
    } else {
        "The crash happened inside Java. Try a newer Java build of the same version, and remove recently added mods."
    };
    finding("Java itself crashed", explanation, frame)
}

// ----- Explanations --------------------------------------------------------

fn first_line<'a>(text: &'a str, needle: &str) -> Option<&'a str> {
    text.lines().find(|l| l.contains(needle)).map(str::trim)
}

/// The number that follows `marker`, as in `class file version 65.0`.
fn number_after(text: &str, marker: &str) -> Option<u32> {
    let rest = &text[text.find(marker)? + marker.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn clip(line: &str) -> String {
    let line = line.trim();
    if line.chars().count() > 220 {
        format!("{}...", line.chars().take(220).collect::<String>())
    } else {
        line.to_string()
    }
}

fn finding(title: &'static str, explanation: impl Into<String>, evidence: Option<&str>) -> Finding {
    Finding { title, explanation: explanation.into(), evidence: evidence.map(clip) }
}

/// The mod an error message names, with that line.
fn suspect_mod<'a>(log: &'a str, crash: &'a str) -> Option<(String, &'a str)> {
    // Specific error wording only, so ordinary warnings do not accuse a mod.
    const MARKERS: [(&str, char); 3] = [
        ("Mixin apply for mod ", ' '),
        ("due to errors, provided by '", '\''),
        ("Mod File: ", '\n'),
    ];
    for text in [crash, log] {
        for (marker, end) in MARKERS {
            for line in text.lines() {
                if marker.starts_with("Mixin") && !line.contains("failed") {
                    continue;
                }
                let Some((_, rest)) = line.split_once(marker) else { continue };
                let name = rest.split(end).next().unwrap_or_default().trim();
                let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
                if !name.is_empty() && !["minecraft", "java", "fabricloader"].contains(&name) {
                    return Some((name.to_string(), line));
                }
            }
        }
    }
    None
}

/// Likely causes found in the log and crash report, most specific first.
pub fn diagnose(log: &str, crash: &str) -> Vec<Finding> {
    let both = format!("{crash}\n{log}");
    let both = both.as_str();
    let mut out = Vec::new();

    if let Some(line) = first_line(both, "UnsupportedClassVersionError")
        .or_else(|| first_line(both, "Unsupported major.minor version"))
    {
        let needs = number_after(both, "class file version ").map(|v| v.saturating_sub(44));
        let has = number_after(both, "class file versions up to ").map(|v| v.saturating_sub(44));
        let explanation = match (needs, has) {
            (Some(n), Some(h)) => format!(
                "The game or a mod needs Java {n}, but Java {h} is running. Install Java {n} or newer and select it in Settings."
            ),
            (Some(n), None) => format!("The game or a mod needs Java {n} or newer. Select a newer Java in Settings."),
            _ => "The game or a mod needs a newer Java than the one running. Select a newer Java in Settings.".to_string(),
        };
        out.push(finding("Wrong Java version", explanation, Some(line)));
    }

    if let Some(line) = first_line(both, "Could not reserve enough space")
        .or_else(|| first_line(both, "Invalid maximum heap size"))
        .or_else(|| first_line(both, "Could not create the Java Virtual Machine"))
    {
        out.push(finding(
            "Memory setting too high",
            "Java could not start with the memory it was given. Lower the memory limit in Settings, or in the instance Settings tab.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "java.lang.OutOfMemoryError") {
        out.push(finding(
            "Out of memory",
            "The game ran out of memory. Raise the memory limit in Settings, or in the instance Settings tab, or remove heavy mods and shaders.",
            Some(line),
        ));
    }

    let missing = first_line(both, "which is missing!")
        .or_else(|| first_line(both, "Actual version: '[MISSING]'"))
        .or_else(|| first_line(both, "Missing or unsupported mandatory dependencies"))
        .or_else(|| first_line(both, "Unmet dependency listing"))
        .or_else(|| first_line(both, "Incompatible mods found!"))
        .or_else(|| first_line(both, "Mod resolution failed"));
    if let Some(line) = missing {
        out.push(finding(
            "A mod is missing a dependency or is the wrong version",
            "The mod loader stopped because a mod needs another mod, or a different version of one. Install the missing mod (often Fabric API or a library), or update the mods named below.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "Duplicate mods found").or_else(|| first_line(both, "Found duplicate mods")) {
        out.push(finding(
            "The same mod is installed twice",
            "Two files provide the same mod. Remove the older file from the Mods tab.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "Mixin apply failed")
        .or_else(|| first_line(both, "MixinApplyError"))
        .or_else(|| first_line(both, "Mixin transformation of"))
    {
        out.push(finding(
            "A mod failed to patch the game",
            "Usually a mod built for another Minecraft version, or two mods that conflict. Check the mod named in the line below.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "NoSuchMethodError")
        .or_else(|| first_line(both, "NoSuchFieldError"))
        .or_else(|| first_line(both, "NoClassDefFoundError"))
        .or_else(|| first_line(both, "ClassNotFoundException"))
    {
        out.push(finding(
            "A mod does not match its libraries",
            "A mod is looking for code that is not there. This usually means a missing dependency, or mods made for different versions. Update the mods, or remove the one named in the crash report.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "ZipException")
        .or_else(|| first_line(both, "Invalid or corrupt jarfile"))
        .or_else(|| first_line(both, "zip file is empty"))
    {
        out.push(finding(
            "A file is damaged",
            "A mod or game file could not be read as an archive. Reinstall the mod that failed to download, or reinstall the instance's game files.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(both, "GLFW error") {
        out.push(finding(
            "Graphics could not start",
            "OpenGL or the window could not be created. Update the graphics driver and check that the system provides OpenGL 3.2 or newer.",
            Some(line),
        ));
    }

    if let Some(line) = first_line(crash, "Suspected Mods:") {
        let mods = line.trim_start_matches("Suspected Mods:").trim();
        if !mods.is_empty() && !mods.eq_ignore_ascii_case("none") {
            out.push(finding(
                "The crash report names suspect mods",
                "These mods were on the stack when the game crashed. Try updating or removing them.",
                Some(line),
            ));
        }
    }
    if let Some((name, line)) = suspect_mod(log, crash) {
        out.insert(0, finding(
            "Suspect mod",
            format!("The error points to \"{name}\". Update it, or disable it and start the game again."),
            Some(line),
        ));
    }
    if let Some(line) = first_line(crash, "Description:") {
        out.push(finding("What the game was doing", "The crash report describes the failure like this.", Some(line)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(log: &str, crash: &str) -> Vec<&'static str> {
        diagnose(log, crash).into_iter().map(|f| f.title).collect()
    }

    #[test]
    fn finds_levels_and_keeps_stack_traces_with_their_error() {
        let text = "[21:30:45] [main/INFO]: Starting\n[21:30:46] [Render thread/WARN]: Slow\n\
            [21:30:47] [main/ERROR] [mod]: Failed\njava.lang.Exception: x\n\tat a.b(C.java:1)\n\
            [21:30:48] [main/INFO]: Done\n";
        let lines = parse(text);
        let levels: Vec<Level> = lines.iter().map(|l| l.level).collect();
        assert_eq!(
            levels,
            [Level::Info, Level::Warn, Level::Error, Level::Error, Level::Error, Level::Info]
        );
        assert!(Filter::Errors.allows(Level::Error) && !Filter::Errors.allows(Level::Warn));
        assert!(Filter::Warnings.allows(Level::Warn) && !Filter::Warnings.allows(Level::Info));
    }

    #[test]
    fn keeps_only_the_last_lines() {
        let text: String = (0..MAX_LINES + 50).map(|i| format!("[00:00:00] [main/INFO]: {i}\n")).collect();
        let lines = parse(&text);
        assert_eq!(lines.len(), MAX_LINES);
        assert!(lines.last().unwrap().text.ends_with(&(MAX_LINES + 49).to_string()));
    }

    #[test]
    fn explains_the_java_version() {
        let log = "Caused by: java.lang.UnsupportedClassVersionError: net/x/Y has been compiled by a more recent \
            version of the Java Runtime (class file version 65.0), this version of the Java Runtime only \
            recognizes class file versions up to 61.0";
        let found = diagnose(log, "");
        assert_eq!(found[0].title, "Wrong Java version");
        assert!(found[0].explanation.contains("needs Java 21") && found[0].explanation.contains("Java 17 is running"));
    }

    #[test]
    fn explains_memory_problems() {
        assert_eq!(titles("Exception in thread: java.lang.OutOfMemoryError: Java heap space", ""), ["Out of memory"]);
        assert_eq!(titles("Error occurred during initialization of VM\nCould not reserve enough space for 9437184KB object heap", ""), ["Memory setting too high"]);
    }

    #[test]
    fn explains_missing_dependencies() {
        let fabric = "- Mod 'Sodium' (sodium) 0.5.0 requires any version of fabric-api, which is missing!";
        assert_eq!(titles(fabric, ""), ["A mod is missing a dependency or is the wrong version"]);
        let forge = "Mod ID: 'create', Requested by: 'x', Expected range: '[1,)', Actual version: '[MISSING]'";
        assert_eq!(titles(forge, ""), ["A mod is missing a dependency or is the wrong version"]);
    }

    #[test]
    fn reads_the_crash_report() {
        let crash = "---- Minecraft Crash Report ----\nDescription: Exception ticking world\n\
            java.lang.NullPointerException\nSuspected Mods: Lithium (lithium)\n";
        let found = diagnose("", crash);
        assert_eq!(found[0].title, "The crash report names suspect mods");
        assert_eq!(found[1].title, "What the game was doing");
        assert_eq!(found[1].evidence.as_deref(), Some("Description: Exception ticking world"));
        assert!(titles("", "Suspected Mods: None\n").is_empty());
    }

    #[test]
    fn explains_jvm_crashes() {
        let driver = "#\n# Problematic frame:\n# C  [libgallium-25.so+0x1234]\n#\n";
        let found = diagnose_jvm(driver);
        assert!(found.explanation.contains("graphics driver"));
        assert_eq!(found.evidence.as_deref(), Some("C  [libgallium-25.so+0x1234]"));
        let memory = "# There is insufficient memory for the Java Runtime Environment to continue.\n";
        assert_eq!(diagnose_jvm(memory).title, "Java ran out of system memory");
    }

    #[test]
    fn names_the_suspect_mod() {
        let log = "[main/ERROR]: Mixin apply for mod sodium failed sodium.mixins.json:Foo";
        assert!(diagnose(log, "")[0].explanation.contains("\"sodium\""));
    }

    #[test]
    fn a_clean_log_has_no_findings() {
        assert!(diagnose("[00:00:00] [main/INFO]: Setting user: Steve\n", "").is_empty());
    }

    #[test]
    fn long_evidence_is_clipped() {
        let line = format!("java.lang.OutOfMemoryError {}", "x".repeat(500));
        let found = diagnose(&line, "");
        assert!(found[0].evidence.as_ref().unwrap().chars().count() <= 223);
    }
}

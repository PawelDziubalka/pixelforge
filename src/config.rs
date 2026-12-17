//! Machine-specific configuration, kept out of git.
//!
//! Every setting comes from the environment or from a `.env` file (`KEY=VALUE` lines, `#` comments)
//! next to the executable; a real environment variable wins. Only `PIXELFORGE_*` keys are read.
//!
//! A `.env` in the current directory is deliberately ignored: MCP clients start the server inside
//! whatever project is open, so a foreign repo could otherwise ship `PIXELFORGE_ROOTS=C:\` and widen
//! the sandbox to the whole disk. Only files the user placed next to the binary are trusted.
//!
//! - `PIXELFORGE_HOME`  work dir with `sprites/`, `palettes/`, `out/` (default `%LOCALAPPDATA%\pixelforge`).
//! - `PIXELFORGE_ROOTS` extra directories tools may read and write, separated like `PATH`
//!   (`;` on Windows, `:` elsewhere). Paths outside the work dir and these roots are refused.

use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

pub struct Config {
    vars: HashMap<String, String>,
}

impl Config {
    /// Real environment first, then `.env` next to the executable (never the current directory, see module docs).
    pub fn load() -> Config {
        let mut vars = HashMap::new();
        if let Some(text) = std::env::current_exe()
            .ok()
            .and_then(|e| std::fs::read_to_string(e.parent()?.join(".env")).ok())
        {
            vars.extend(parse_env(&text));
        }
        for (k, v) in std::env::vars() {
            if k.starts_with("PIXELFORGE_") {
                vars.insert(k, v);
            }
        }
        Config { vars }
    }

    #[cfg(test)]
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Config {
        Config {
            vars: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.vars.get(key).map(String::as_str).filter(|v| !v.is_empty())
    }

    pub fn home(&self) -> PathBuf {
        self.get("PIXELFORGE_HOME").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("pixelforge")
        })
    }

    pub fn extra_roots(&self) -> Vec<PathBuf> {
        self.get("PIXELFORGE_ROOTS")
            .map(|s| std::env::split_paths(s).filter(|p| !p.as_os_str().is_empty()).collect())
            .unwrap_or_default()
    }
}

fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.strip_prefix("export ").unwrap_or(l).split_once('=')?;
            let k = k.trim();
            if !k.starts_with("PIXELFORGE_") {
                return None;
            }
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                .unwrap_or(v);
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

/// Directories a tool call may touch. Stored canonicalized, so links and `..` cannot escape them.
pub struct Roots {
    dirs: Vec<PathBuf>,
}

impl Roots {
    /// `home` must exist. Extra roots that do not exist are skipped with a warning on stderr.
    pub fn new(home: &Path, extra: &[PathBuf]) -> Result<Roots> {
        let mut dirs = vec![std::fs::canonicalize(home).with_context(|| format!("work dir {}", home.display()))?];
        for r in extra {
            match std::fs::canonicalize(r) {
                Ok(c) => dirs.push(c),
                Err(e) => eprintln!("pixelforge: PIXELFORGE_ROOTS entry {} skipped: {e}", r.display()),
            }
        }
        Ok(Roots { dirs })
    }

    pub fn list(&self) -> String {
        self.dirs.iter().map(|d| display(d)).collect::<Vec<_>>().join(", ")
    }

    /// Resolved form of `p` (links and `..` gone) if it lies inside one of the roots; the file itself need not
    /// exist yet. Callers must use the returned path, never `p`, so later prefix checks see the real location.
    pub fn check(&self, p: &Path) -> Result<PathBuf> {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()?.join(p)
        };
        // canonicalize the longest existing prefix; the rest must be plain names
        let mut base = abs.as_path();
        while !base.exists() {
            base = match base.parent() {
                Some(b) => b,
                None => bail!("path {} has no existing parent", abs.display()),
            };
        }
        let rest = abs.strip_prefix(base).unwrap_or(Path::new(""));
        if rest
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            bail!("path {} must not contain '..'", abs.display())
        }
        let canon = std::fs::canonicalize(base)?;
        // join("") would append a trailing separator and break reading an existing file
        let real = if rest.as_os_str().is_empty() {
            canon
        } else {
            canon.join(rest)
        };
        if self.dirs.iter().any(|d| real.starts_with(d)) {
            Ok(simplify(&real))
        } else {
            bail!(
                "path {} is outside the allowed folders ({}); add its folder to PIXELFORGE_ROOTS",
                abs.display(),
                self.list()
            )
        }
    }
}

/// Path without the Windows `\\?\` prefix that canonicalize adds.
fn display(p: &Path) -> String {
    simplify(p).to_string_lossy().to_string()
}

/// Canonical path in its everyday form: `\\?\C:\x` -> `C:\x` (drive paths only; UNC and other verbatim
/// forms stay as they are). Keeps messages and manifest paths readable; std re-adds the prefix for long paths.
pub fn simplify(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest)
            if rest.len() >= 3 && rest.as_bytes()[0].is_ascii_alphabetic() && &rest.as_bytes()[1..3] == br":\" =>
        {
            PathBuf::from(rest)
        }
        _ => p.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_file_only_pixelforge_keys() {
        let v = parse_env("# c\nPIXELFORGE_HOME=\"C:/w\"\nexport PIXELFORGE_ROOTS='a;b'\nAPI_KEY=x\n\n");
        assert_eq!(
            v,
            vec![
                ("PIXELFORGE_HOME".into(), "C:/w".into()),
                ("PIXELFORGE_ROOTS".into(), "a;b".into())
            ]
        );
    }

    #[test]
    fn simplify_drive_paths_only() {
        assert_eq!(simplify(Path::new(r"\\?\D:\a\b")), PathBuf::from(r"D:\a\b"));
        assert_eq!(simplify(Path::new(r"\\?\UNC\srv\s")), PathBuf::from(r"\\?\UNC\srv\s"));
        assert_eq!(simplify(Path::new(r"\\?\a€x")), PathBuf::from(r"\\?\a€x"));
        assert_eq!(simplify(Path::new("/home/x")), PathBuf::from("/home/x"));
    }

    #[test]
    fn roots_from_config() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let c = Config::from_pairs(&[("PIXELFORGE_ROOTS", &format!("one{sep}{sep}two"))]);
        assert_eq!(c.extra_roots(), vec![PathBuf::from("one"), PathBuf::from("two")]);
    }

    #[test]
    fn check_confines_paths() {
        let t = std::env::temp_dir().join(format!("pixelforge_roots_{}", std::process::id()));
        let (home, extra, outside) = (t.join("home"), t.join("extra"), t.join("outside"));
        for d in [&home, &extra, &outside] {
            std::fs::create_dir_all(d).unwrap();
        }
        let r = Roots::new(&home, &[extra.clone(), t.join("missing")]).unwrap();
        assert!(r.check(&home.join("sprites/new/a.pf.json")).is_ok());
        assert!(r.check(&extra.join("a.png")).is_ok());
        assert!(r.check(&outside.join("a.png")).is_err());
        assert!(r.check(&home.join("..").join("outside").join("a.png")).is_err());
        assert!(
            r.check(&home.join("nope").join("..").join("..").join("outside"))
                .is_err()
        );
        // resolved path comes back: no `..`, inside the canonical root
        let got = r.check(&home.join("..").join("extra").join("a.png")).unwrap();
        assert!(
            !got.components().any(|c| c == Component::ParentDir),
            "{}",
            got.display()
        );
        assert!(
            got.starts_with(simplify(&std::fs::canonicalize(&extra).unwrap())),
            "{}",
            got.display()
        );
        assert!(!got.to_string_lossy().starts_with(r"\\?\"));
        // an existing file stays a readable file after check
        std::fs::write(extra.join("f.txt"), "x").unwrap();
        let f = r.check(&extra.join("f.txt")).unwrap();
        assert!(f.is_file(), "{}", f.display());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "x");
        std::fs::remove_dir_all(&t).unwrap();
    }
}

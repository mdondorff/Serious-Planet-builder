//! What this binary is (VIEW-085): the commit and branch of the working tree it was compiled in (recorded by `build.rs`, never asked of
//! git at run time, so a binary run from another checkout still names its own commit) and the variant label of this run.

use planet_frame::overlay::{label_of, BuildInfo, BuildStamp, LABEL_ALIAS_VAR, LABEL_VAR};

/// The commit and branch of the build.
pub fn info() -> BuildInfo {
    BuildInfo { commit: env!("PLANET_BUILD_COMMIT").to_string(), branch: env!("PLANET_BUILD_BRANCH").to_string() }
}

/// The variant label of this run: `PLANET_LABEL`, else `PLANET_SPIKE_O3_LABEL`, else `main`. Read once.
pub fn label() -> String {
    static LABEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LABEL
        .get_or_init(|| {
            let (a, b) = (std::env::var(LABEL_VAR).ok(), std::env::var(LABEL_ALIAS_VAR).ok());
            label_of(a.as_deref(), b.as_deref())
        })
        .clone()
}

/// Compact alphanumeric build hash (`< 16` ASCII alphanumeric chars) derived from a `PLANET_BUILD_COMMIT` string:
/// 12 lowercase hex chars when clean, 13 chars (`<12-hex>d`) when dirty, or `"unknown"` when git is absent.
pub fn short_hash_of(commit: &str) -> String {
    let (base, dirty) = match commit.split_once('+') {
        Some((b, _)) => (b, true),
        None => (commit, false),
    };
    let clean: String = base.chars().filter(char::is_ascii_alphanumeric).take(12).map(|c| c.to_ascii_lowercase()).collect();
    if clean.is_empty() || clean == "unknown" {
        return "unknown".to_string();
    }
    if dirty {
        format!("{clean}d")
    } else {
        clean
    }
}

/// Compact alphanumeric build hash (`< 16` ASCII alphanumeric chars) for this compiled binary.
pub fn short_hash() -> String {
    short_hash_of(env!("PLANET_BUILD_COMMIT"))
}

/// What a bundle records of this run: the label and the branch of the build.
pub fn stamp() -> BuildStamp {
    BuildStamp { label: label(), branch: info().branch }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: VIEW-085, TEST-186
    #[test]
    fn the_build_information_is_the_compiled_in_one_and_never_empty() {
        let b = info();
        assert_eq!(b.commit, env!("PLANET_BUILD_COMMIT"));
        assert_eq!(b.branch, env!("PLANET_BUILD_BRANCH"));
        assert!(!b.branch.is_empty() && !b.branch.contains(char::is_whitespace), "{b:?}");
        let hash = b.commit.split('+').next().unwrap_or("");
        assert!(
            hash == "unknown" || (hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit())),
            "a commit is a 40-digit hash or unknown: {}",
            b.commit
        );
        assert_eq!(stamp().branch, b.branch, "the bundle's branch is the build's");
        assert!(!stamp().label.is_empty() && !stamp().label.contains(char::is_whitespace), "the label is one word");
        let sh = short_hash();
        assert!(planet_frame::repro::is_valid_short_build_hash(&sh), "short build hash must be <16 alphanumeric chars: {sh}");
    }

    // spec: VIEW-085, CON-19
    #[test]
    fn short_hash_of_formats_clean_dirty_and_unknown_under_sixteen_alphanumeric_chars() {
        let clean = short_hash_of("1815dd3856ede2cddf237ccde4d74a7c913129e0");
        assert_eq!(clean, "1815dd3856ed");
        assert!(planet_frame::repro::is_valid_short_build_hash(&clean));

        let dirty = short_hash_of("1815dd3856ede2cddf237ccde4d74a7c913129e0+dirty");
        assert_eq!(dirty, "1815dd3856edd");
        assert!(planet_frame::repro::is_valid_short_build_hash(&dirty));
        assert_ne!(clean, dirty);

        let unk = short_hash_of("unknown");
        assert_eq!(unk, "unknown");
        assert!(planet_frame::repro::is_valid_short_build_hash(&unk));
    }
}

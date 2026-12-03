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
    }
}

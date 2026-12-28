//! The folders apps are installed in.

use std::path::{Path, PathBuf};

/// The two Applications folders, in the order in which they are tried.
pub(crate) struct Applications {
    /// `/Applications`, for all users; only administrators may write to it.
    pub(crate) system: PathBuf,
    /// `~/Applications`; it does not exist until someone creates it.
    pub(crate) user: PathBuf,
}

impl Applications {
    pub(crate) fn of_user() -> Result<Applications, String> {
        let home = std::env::home_dir()
            .filter(|home| home.is_absolute())
            .ok_or("Cannot find your home folder.")?;
        Ok(Applications {
            system: "/Applications".into(),
            user: home.join("Applications"),
        })
    }

    /// Whether `bundle` lies in one of them, at any depth.
    pub(crate) fn contain(&self, bundle: &Path) -> bool {
        bundle.starts_with(&self.system) || bundle.starts_with(&self.user)
    }

    /// A new, empty working folder in the first Applications folder the user may write to. It
    /// removes itself; renaming from it into the Applications folder stays on one volume.
    pub(crate) fn staging_folder(&self) -> Result<(PathBuf, tempfile::TempDir), String> {
        let staging_in = |folder: &Path| {
            tempfile::Builder::new()
                .prefix(".self-install-")
                .tempdir_in(folder)
        };
        if let Ok(staging) = staging_in(&self.system) {
            return Ok((self.system.clone(), staging));
        }
        std::fs::create_dir_all(&self.user)
            .and_then(|()| staging_in(&self.user))
            .map(|staging| (self.user.clone(), staging))
            .map_err(|error| format!("Cannot write to {}: {error}", self.user.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_in_subfolders_are_installed_too() {
        let applications = Applications {
            system: "/Applications".into(),
            user: "/Users/test/Applications".into(),
        };
        for (bundle, installed) in [
            ("/Applications/Demo.app", true),
            ("/Applications/Tools/Demo.app", true),
            ("/Users/test/Applications/Demo.app", true),
            ("/Users/test/Downloads/Demo.app", false),
            ("/Volumes/Demo/Demo.app", false),
            ("/Applications Old/Demo.app", false),
        ] {
            assert_eq!(
                applications.contain(Path::new(bundle)),
                installed,
                "{bundle}"
            );
        }
    }

    #[test]
    fn the_users_folder_is_created_when_the_systems_is_closed() {
        let root = tempfile::tempdir().unwrap();
        let applications = Applications {
            system: root.path().join("closed"),
            user: root.path().join("home/Applications"),
        };
        let (folder, staging) = applications.staging_folder().unwrap();
        assert_eq!(folder, applications.user);
        assert!(staging.path().starts_with(&folder));
        drop(staging);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);

        std::fs::create_dir(&applications.system).unwrap();
        assert_eq!(
            applications.staging_folder().unwrap().0,
            applications.system
        );
    }
}

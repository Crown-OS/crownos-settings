//! The sentences about what an update does to the running system.

use crate::net::updates::{NextRelease, RolledBack};

/// The restart the user must do after the install, and the packages that make
/// it bigger than the release asks for.
pub fn after_update_line(next: &NextRelease) -> String {
    let mut line = format!(
        "After the update: {}.",
        next.restart_after_install().button_label()
    );
    if let Some(need) = next
        .needed_restart
        .as_ref()
        .filter(|need| need.kind > next.restart)
    {
        let packages: Vec<&str> = need.packages.iter().map(AsRef::as_ref).collect();
        line.push_str(&format!(" It updates {}.", packages.join(", ")));
    }
    line
}

pub fn rolled_back_title(rolled_back: &RolledBack) -> String {
    format!("You went back to {}", rolled_back.restored)
}

pub fn rollback_instructions(previous: &str, architecture: &str) -> String {
    let entry = match architecture {
        "aarch64" => format!("the previous CrownOS {previous} entry (crownos-rollback.efi)"),
        _ => format!("Rollback to CrownOS {previous}"),
    };
    format!("To go back, hold Space while the computer starts and choose {entry}.")
}

pub fn rolled_back_body(rolled_back: &RolledBack) -> String {
    format!(
        "The update to {} is held until you choose to try again.",
        rolled_back.failed
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::updates::{
        DownloadStatus, PackageName, RestartKind, RestartNeed, SnapperNumber,
    };

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn rollback_names_the_entry_installed_by_each_boot_manager() {
        let arm = rollback_instructions("0.4.1", "aarch64");
        assert!(arm.contains("crownos-rollback.efi"));
        assert!(arm.contains("CrownOS 0.4.1"));
        assert!(!arm.contains("Rollback to CrownOS"));
        assert!(rollback_instructions("0.4.1", "x86_64").contains("Rollback to CrownOS 0.4.1"));
    }

    fn release(
        restart: RestartKind,
        needed: Option<(RestartKind, &[&str])>,
    ) -> Result<NextRelease, Box<dyn std::error::Error>> {
        let needed_restart = match needed {
            Some((kind, names)) => Some(RestartNeed {
                kind,
                packages: names
                    .iter()
                    .map(|name| PackageName::try_from(*name))
                    .collect::<Result<_, _>>()?,
            }),
            None => None,
        };
        Ok(NextRelease {
            version: "0.4.1".parse()?,
            restart,
            notes: None,
            new_packages: Vec::new(),
            download: DownloadStatus::Complete,
            needed_restart,
        })
    }

    #[test]
    fn a_kernel_update_names_the_restart_and_its_packages() -> Outcome {
        let next = release(
            RestartKind::Session,
            Some((RestartKind::Reboot, &["linux", "nvidia-utils"])),
        )?;
        assert_eq!(
            after_update_line(&next),
            "After the update: Restart computer. It updates linux, nvidia-utils."
        );
        Ok(())
    }

    #[test]
    fn the_release_restart_alone_names_no_packages() -> Outcome {
        let plain = release(RestartKind::Session, None)?;
        assert_eq!(
            after_update_line(&plain),
            "After the update: Restart desktop."
        );
        let not_bigger = release(
            RestartKind::Reboot,
            Some((RestartKind::SoftReboot, &["glibc"])),
        )?;
        assert_eq!(
            after_update_line(&not_bigger),
            "After the update: Restart computer."
        );
        Ok(())
    }

    #[test]
    fn a_rollback_says_where_the_user_is_and_what_is_held() -> Outcome {
        let rolled_back = RolledBack {
            failed: "0.4.0".parse()?,
            restored: "0.3.0".parse()?,
            snapshot: SnapperNumber(7),
        };
        assert_eq!(rolled_back_title(&rolled_back), "You went back to 0.3.0");
        assert_eq!(
            rolled_back_body(&rolled_back),
            "The update to 0.4.0 is held until you choose to try again."
        );
        Ok(())
    }
}

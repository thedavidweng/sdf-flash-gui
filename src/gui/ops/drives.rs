//! Drive list refresh (apply lives on AppState).
use crate::drive;
use crate::gui::state::AppState;

pub fn refresh_drives(state: &mut AppState) {
    let drives = drive::enumerate_drives();
    state.apply_drive_list(drives);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::ops::testkit::*;

    #[test]
    fn refresh_drives_empty() {
        let mut state = AppState::new_no_backend();
        state.drive.selected_drive = Some(0);
        refresh_drives(&mut state);
        assert!(
            !state.drive.drives.is_empty() || state.drive.selected_drive.is_none(),
            "when no drives found, selected_drive must be None"
        );
    }

    #[test]
    fn apply_drive_list_selects_first_when_unselected() {
        let mut state = AppState::new_no_backend();
        state.drive.selected_drive = None;
        state.apply_drive_list(vec![test_drive()]);
        assert_eq!(state.drive.selected_drive, Some(0));
        let status = &state.runtime.status_message;
        assert!(status.to_lowercase().contains("ready"), "status: {status}");
    }

    #[test]
    fn apply_drive_list_clears_selection_when_empty() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(test_drive());
        state.drive.selected_drive = Some(0);
        state.apply_drive_list(vec![]);
        assert_eq!(state.drive.selected_drive, None);
        assert!(state.drive.drives.is_empty());
    }

    #[test]
    fn apply_drive_list_reselects_by_identity() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(crate::drive::Drive {
            device: "/dev/sg1".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.apply_drive_list(vec![crate::drive::Drive {
            device: "/dev/sg9".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        }]);
        assert_eq!(state.drive.selected_drive, Some(0));
        assert_eq!(state.drive.drives[0].device, "/dev/sg9");
    }

    #[test]
    fn apply_drive_list_index_shift_same_path_invalidates_probe() {
        let mut state = AppState::new_no_backend();
        let target = crate::drive::Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        };
        state.drive.drives.push(target.clone());
        state.drive.selected_drive = Some(0);
        state.drive.last_probed_drive = Some(0);
        state.drive.drive_probed = true;
        state.drive.drive_mt1959 = true;
        let filler = crate::drive::Drive {
            device: "/dev/sr9".into(),
            vendor: "OTHER".into(),
            product: "X".into(),
            revision: "0".into(),
            ..Default::default()
        };
        state.apply_drive_list(vec![filler, target]);
        assert_eq!(state.drive.selected_drive, Some(1));
        assert!(state.drive.last_probed_drive.is_none());
        assert!(!state.drive.drive_probed);
        assert!(!state.drive.drive_mt1959);
    }

    #[test]
    fn apply_drive_list_same_path_new_identity_invalidates_probe() {
        let mut state = AppState::new_no_backend();
        state.drive.drives.push(crate::drive::Drive {
            device: "/dev/sr0".into(),
            vendor: "HL-DT-ST".into(),
            product: "BU40N".into(),
            revision: "1.03".into(),
            ..Default::default()
        });
        state.drive.selected_drive = Some(0);
        state.drive.last_probed_drive = Some(0);
        state.drive.drive_probed = true;
        state.drive.drive_mt1959 = true;
        state.drive.drive_encrypted_firmware = true;
        state.drive.drive_sdf_version = Some("0x00A6".into());
        state.apply_drive_list(vec![crate::drive::Drive {
            device: "/dev/sr0".into(),
            vendor: "PIONEER".into(),
            product: "BD-RW".into(),
            revision: "1.00".into(),
            ..Default::default()
        }]);
        assert_eq!(state.drive.selected_drive, Some(0));
        assert!(state.drive.last_probed_drive.is_none());
        assert!(!state.drive.drive_probed);
        assert!(!state.drive.drive_mt1959);
        assert!(!state.drive.drive_encrypted_firmware);
        assert!(state.drive.drive_sdf_version.is_none());
    }

    #[test]
    fn apply_drive_list_keeps_existing_selection() {
        let mut state = AppState::new_no_backend();
        let d = test_drive();
        state.drive.drives.push(d.clone());
        state.drive.selected_drive = Some(0);
        state.apply_drive_list(vec![d]);
        assert_eq!(state.drive.selected_drive, Some(0));
    }
}

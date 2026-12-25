//! Taking out every disk that was plugged in: sticks, cards, discs and drives behind a dock.

use super::wide;
use crate::system::{Answer, Failure, Feedback};
use ajar_core::tr;
use std::time::Duration;
use windows::core::{Result, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_REMOVABLE};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
impl Handle {
    /// Without any access a device can still be asked what it is.
    fn open(path: &str, access: u32) -> Result<Self> {
        let path = wide(path);
        unsafe { CreateFileW(PCWSTR(path.as_ptr()), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) }.map(Self)
    }
    fn tell<I>(&self, code: u32, input: Option<&I>) -> Result<()> {
        let (at, size) = (input.map(|i| i as *const I as *const _), input.map_or(0, |_| size_of::<I>() as u32));
        unsafe { DeviceIoControl(self.0, code, at, size, None, 0, Some(&mut 0), None) }
    }
    fn ask<I, O: Default>(&self, code: u32, input: Option<&I>) -> Result<O> {
        let mut out = O::default();
        let (at, size) = (input.map(|i| i as *const I as *const _), input.map_or(0, |_| size_of::<I>() as u32));
        unsafe { DeviceIoControl(self.0, code, at, size, Some(&mut out as *mut O as *mut _), size_of::<O>() as u32, Some(&mut 0), None) }?;
        Ok(out)
    }
    /// The physical disk behind it.
    fn disk(&self) -> Option<u32> {
        self.ask::<(), STORAGE_DEVICE_NUMBER>(IOCTL_STORAGE_GET_DEVICE_NUMBER, None).ok().map(|n| n.DeviceNumber)
    }
    fn is_plugged_in(&self) -> bool {
        let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        self.ask::<_, STORAGE_DEVICE_DESCRIPTOR>(IOCTL_STORAGE_QUERY_PROPERTY, Some(&query))
            .is_ok_and(|d| [BusTypeUsb, BusType1394].contains(&d.BusType))
    }
}

struct Volume {
    letter: char,
    /// None for a disc, which is taken out of its drive rather than the drive with it.
    disk: Option<u32>,
}
impl Volume {
    fn handle(letter: char, access: u32) -> Result<Handle> {
        Handle::open(&format!("\\\\.\\{letter}:"), access)
    }
    fn is_there(&self) -> bool {
        Self::handle(self.letter, 0).is_ok_and(|h| h.tell::<()>(IOCTL_STORAGE_CHECK_VERIFY2, None).is_ok())
    }
}

fn plugged_in() -> Vec<Volume> {
    let system = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next()).unwrap_or('C');
    let system_disk = Volume::handle(system, 0).ok().and_then(|h| h.disk());
    let letters = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(i, letter)| letters & (1 << i) != 0 && *letter != system)
        .filter_map(|(_, letter)| {
            let root = wide(&format!("{letter}:\\"));
            let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
            let handle = Volume::handle(letter, 0).ok()?;
            let external = handle.is_plugged_in();
            // Never one of this PC's own, nor a share. A dock's hard disk calls itself fixed.
            let wanted = kind == DRIVE_REMOVABLE || kind == DRIVE_CDROM || (kind == DRIVE_FIXED && external);
            let disk = handle.disk().filter(|_| external && kind != DRIVE_CDROM);
            let volume = Volume { letter, disk };
            (wanted && (disk.is_none() || disk != system_disk) && volume.is_there()).then_some(volume)
        })
        .collect()
}

/// The device node of a physical disk.
fn node(disk: u32) -> Option<u32> {
    let mut length = 0;
    unsafe {
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let ok = |r: CONFIGRET| (r == CR_SUCCESS).then_some(());
        ok(CM_Get_Device_Interface_List_SizeW(&mut length, &GUID_DEVINTERFACE_DISK, None, present))?;
        let mut names = vec![0u16; length as usize];
        ok(CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_DISK, None, &mut names, present))?;
        let names = String::from_utf16_lossy(&names);
        let name = names.split('\0').filter(|n| !n.is_empty()).find(|n| Handle::open(n, 0).is_ok_and(|h| h.disk() == Some(disk)))?;
        let (mut id, mut size, mut kind) = ([0u16; 512], 1024, DEVPROPTYPE::default());
        let name = wide(name);
        let out = Some(id.as_mut_ptr() as *mut u8);
        ok(CM_Get_Device_Interface_PropertyW(PCWSTR(name.as_ptr()), &DEVPKEY_Device_InstanceId, &mut kind, out, &mut size, 0))?;
        let mut node = 0;
        ok(CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL))?;
        Some(node)
    }
}
/// What "Safely Remove Hardware" does: the disk's parent is the thing that was plugged in.
fn remove(disk: u32) -> bool {
    let Some(disk) = node(disk) else { return false };
    let (mut parent, mut veto, mut by) = (0, PNP_VetoTypeUnknown, [0u16; 260]);
    unsafe {
        CM_Get_Parent(&mut parent, disk, 0) == CR_SUCCESS
            && CM_Request_Device_EjectW(parent, Some(&mut veto), Some(&mut by), 0) == CR_SUCCESS
            && veto == PNP_VetoTypeUnknown
    }
}
fn eject_medium(letter: char) -> Result<()> {
    let volume = Volume::handle(letter, GENERIC_READ.0 | GENERIC_WRITE.0).or_else(|_| Volume::handle(letter, GENERIC_READ.0))?;
    // Nobody else may be using it, or something would be lost.
    let mut locked = volume.tell::<()>(FSCTL_LOCK_VOLUME, None);
    for _ in 0..9 {
        if locked.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
        locked = volume.tell::<()>(FSCTL_LOCK_VOLUME, None);
    }
    locked?;
    volume.tell::<()>(FSCTL_DISMOUNT_VOLUME, None)?;
    volume.tell(IOCTL_STORAGE_MEDIA_REMOVAL, Some(&PREVENT_MEDIA_REMOVAL { PreventMediaRemoval: false }))?;
    volume.tell::<()>(IOCTL_STORAGE_EJECT_MEDIA, None)
}

pub fn all() -> Answer {
    let (mut ejected, mut failures) = (0, vec![]);
    for v in plugged_in() {
        // Taking one volume takes the device, so its siblings may be gone already.
        if !v.is_there() {
            continue;
        }
        let out = v.disk.is_some_and(remove) || eject_medium(v.letter).is_ok();
        // One that complains and still leaves no volume behind did go.
        if out || !v.is_there() {
            ejected += 1;
        } else {
            failures.push(tr!("%@: another app is using it.", v.letter.to_string()));
        }
    }
    if !failures.is_empty() {
        return Err(Failure::new(tr!("Some disks could not be ejected:\n\n%@", failures.join("\n"))));
    }
    Ok(Some(match ejected {
        0 => Feedback::Nothing(tr!("No Disks to Eject")),
        1 => Feedback::Done(tr!("1 Disk Ejected")),
        n => Feedback::Done(tr!("%@ Disks Ejected", n.to_string())),
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_pcs_own_disks_are_never_ejected() {
        let system = std::env::var("SystemDrive").unwrap().chars().next().unwrap();
        let found: Vec<char> = super::plugged_in().iter().map(|v| v.letter).collect();
        println!("{found:?}");
        assert!(!found.contains(&system));
    }
}

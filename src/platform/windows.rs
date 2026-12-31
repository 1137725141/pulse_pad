use slint::winit_030::winit::window::{Window, WindowAttributes};
use std::{
    fs, io,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
    path::{Path, PathBuf},
    ptr::null,
};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

pub const NETWORK_EXCLUDE: &[&str] = &["lo", "br-*", "vEthernet*", "Loopback*"];
pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}
pub fn default_dir() -> io::Result<PathBuf> {
    profile("LOCALAPPDATA").map(|p| p.join("PulsePad"))
}
fn profile(key: &str) -> io::Result<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other(format!("missing {key}")))
}
pub fn autostart_path() -> io::Result<PathBuf> {
    Ok(profile("APPDATA")?.join("Microsoft/Windows/Start Menu/Programs/Startup/PulsePad.lnk"))
}
pub fn autostart_enabled(path: &Path) -> bool {
    path.is_file()
}
pub fn set_autostart(file: &Path, enabled: bool, exe: &Path) -> io::Result<()> {
    if !enabled {
        return match fs::remove_file(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("missing Startup folder"))?;
    fs::create_dir_all(dir)?;
    // A shortcut stores the executable as a path, never as command text.
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::*,
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(io::Error::other)?;
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(wide(exe).as_ptr()))?;
            if let Some(parent) = exe.parent() {
                link.SetWorkingDirectory(PCWSTR(wide(parent).as_ptr()))?;
            }
            let storage: IPersistFile = link.cast()?;
            storage.Save(PCWSTR(wide(file).as_ptr()), true)
        })();
        CoUninitialize();
        result.map_err(io::Error::other)
    }
}

pub fn supports_alpha(window: &Window) -> bool {
    !window.is_decorated()
}
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    use slint::winit_030::winit::{platform::windows::IconExtWindows, window::Icon};
    let icon = Icon::from_resource(1, Some((32, 32).into())).ok();
    // The software presenter owns WS_EX_LAYERED. Avoid Winit enabling DWM blur.
    attrs.with_transparent(false).with_window_icon(icon)
}
pub fn open_folder(path: PathBuf, ui: slint::Weak<crate::App>) {
    if !crate::collectors::storage::browsable(&path)
        || (unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                windows_sys::core::w!("open"),
                wide(&path).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        } as isize)
            <= 32
    {
        if let Some(ui) = ui.upgrade() {
            ui.invoke_folder_error();
        }
    }
}
pub fn commit_file(from: &Path, to: &Path) -> io::Result<()> {
    if unsafe {
        MoveFileExW(
            wide(from).as_ptr(),
            wide(to).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
pub fn file_id(file: &fs::File) -> io::Result<u64> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow))
}

// Apply the protected DACL at creation, before a single credential byte is
// written. No inherited reader ACEs, even when the data directory is shared.
pub fn create_credential(path: &Path) -> io::Result<fs::File> {
    use std::{os::windows::io::FromRawHandle, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::{LocalFree, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
        Security::{Authorization::*, SECURITY_ATTRIBUTES},
    };
    let path = wide(path);
    let mut descriptor = null_mut();
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            windows_sys::core::w!("D:P(A;;FA;;;SY)(A;;FA;;;OW)"),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let handle = CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_DELETE | FILE_SHARE_WRITE,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        let result = if handle == INVALID_HANDLE_VALUE {
            Err(io::Error::last_os_error())
        } else {
            Ok(fs::File::from_raw_handle(handle))
        };
        LocalFree(descriptor);
        result
    }
}

pub fn private_credential(file: &fs::File, metadata: &fs::Metadata) -> io::Result<bool> {
    use std::{os::windows::fs::MetadataExt, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{Authorization::*, *},
    };
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Ok(false);
    }
    let (mut owner, mut acl, mut descriptor) = (null_mut(), null_mut(), null_mut());
    unsafe {
        let error = GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        );
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        // GetSecurityInfo owns the owner SID, ACL and ACEs until LocalFree.
        let private = !acl.is_null()
            && !owner.is_null()
            && (0..(*acl).AceCount).all(|index| {
                let mut raw = null_mut();
                if GetAce(acl, index.into(), &mut raw) == 0 {
                    return false;
                }
                let header = &*raw.cast::<ACE_HEADER>();
                match header.AceType {
                    1 => true, // ACCESS_DENIED_ACE_TYPE
                    0 => {
                        let ace = &*raw.cast::<ACCESS_ALLOWED_ACE>();
                        let sid = std::ptr::addr_of!(ace.SidStart).cast_mut().cast();
                        EqualSid(sid, owner) != 0
                            || [
                                WinCreatorOwnerRightsSid,
                                WinLocalSystemSid,
                                WinBuiltinAdministratorsSid,
                            ]
                            .iter()
                            .any(|kind| IsWellKnownSid(sid, *kind) != 0)
                    }
                    _ => false,
                }
            });
        LocalFree(descriptor);
        Ok(private)
    }
}

pub fn open_website(link: &'static str, ui: slint::Weak<crate::App>) {
    let url: Vec<u16> = link.encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::core::w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if let Some(ui) = ui.upgrade() {
        crate::about::opened(&ui, link, result as isize > 32);
    }
}

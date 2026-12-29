use super::Adapter;
use ::windows::{
    core::{Interface, GUID, HRESULT},
    Win32::Graphics::DXCore::{
        DXCoreAdapterProperty, DriverDescription, IDXCoreAdapter, IDXCoreAdapterFactory,
        IDXCoreAdapterList, IsHardware, IsIntegrated, DXCORE_ADAPTER_ATTRIBUTE_D3D11_GRAPHICS,
    },
};
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

// Older Windows 10 installations may not have DXCore. Resolve only the
// factory export at runtime and release all interfaces before unloading it.
pub(super) fn discrete() -> Vec<Adapter> {
    unsafe {
        let module = LoadLibraryExW(
            windows_sys::core::w!("dxcore.dll"),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            return Vec::new();
        }
        let models = enumerate(module).unwrap_or_default();
        FreeLibrary(module);
        let mut occurrences = std::collections::HashMap::new();
        models
            .into_iter()
            .map(|name| {
                let count = occurrences.entry(name.to_ascii_lowercase()).or_insert(0);
                let adapter = Adapter {
                    name,
                    occurrence: *count,
                };
                *count += 1;
                adapter
            })
            .collect()
    }
}

unsafe fn enumerate(module: HMODULE) -> Option<Vec<String>> {
    type CreateFactory = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;
    let create: CreateFactory = std::mem::transmute(GetProcAddress(
        module,
        windows_sys::core::s!("DXCoreCreateAdapterFactory"),
    )?);
    let mut raw = null_mut();
    create(&IDXCoreAdapterFactory::IID, &mut raw).ok().ok()?;
    if raw.is_null() {
        return None;
    }
    let factory = IDXCoreAdapterFactory::from_raw(raw);
    let list: IDXCoreAdapterList = factory
        .CreateAdapterList(&[DXCORE_ADAPTER_ATTRIBUTE_D3D11_GRAPHICS])
        .ok()?;
    let mut names = Vec::new();
    for index in 0..list.GetAdapterCount() {
        let Ok(adapter) = list.GetAdapter::<IDXCoreAdapter>(index) else {
            continue;
        };
        if property(&adapter, IsHardware).as_deref() != Some(&[1])
            || property(&adapter, IsIntegrated).as_deref() != Some(&[0])
        {
            continue;
        }
        if let Some(description) = property(&adapter, DriverDescription) {
            let model = String::from_utf8_lossy(&description);
            let model = model.trim_end_matches('\0').trim();
            if !model.is_empty() && !model.chars().any(char::is_control) {
                names.push(model.to_owned());
            }
        }
    }
    Some(names)
}

unsafe fn property(adapter: &IDXCoreAdapter, key: DXCoreAdapterProperty) -> Option<Vec<u8>> {
    if !adapter.IsPropertySupported(key) {
        return None;
    }
    let size = adapter.GetPropertySize(key).ok()?;
    if !(1..=4096).contains(&size) {
        return None;
    }
    let mut bytes = vec![0u8; size];
    adapter
        .GetProperty(key, size, bytes.as_mut_ptr().cast())
        .ok()?;
    Some(bytes)
}

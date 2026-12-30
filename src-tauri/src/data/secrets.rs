use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const SECRETS_FILE: &str = "secrets.dpapi";

// shortcut: Windows DPAPI only; add keyring crate if macOS/Linux builds are needed.
#[cfg(target_os = "windows")]
mod dpapi {
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            data_descr: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt_struct: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            data_in: *const DataBlob,
            data_descr: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt_struct: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(hmem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let len = u32::try_from(plaintext.len())
            .map_err(|_| "Secret payload exceeds DPAPI size limit.".to_string())?;
        let input = DataBlob {
            cb_data: len,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        // SAFETY: `input` stays alive for the call; `output.pb_data` is copied then freed via LocalFree.
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("Windows DPAPI CryptProtectData failed.".to_string());
        }
        let bytes = unsafe {
            let slice = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize);
            let vec = slice.to_vec();
            LocalFree(output.pb_data as *mut std::ffi::c_void);
            vec
        };
        Ok(bytes)
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let len = u32::try_from(ciphertext.len())
            .map_err(|_| "Encrypted secret payload exceeds DPAPI size limit.".to_string())?;
        let input = DataBlob {
            cb_data: len,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        // SAFETY: `input` stays alive for the call; `output.pb_data` is copied then freed via LocalFree.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("Windows DPAPI CryptUnprotectData failed.".to_string());
        }
        let bytes = unsafe {
            let slice = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize);
            let vec = slice.to_vec();
            LocalFree(output.pb_data as *mut std::ffi::c_void);
            vec
        };
        Ok(bytes)
    }
}

#[cfg(not(target_os = "windows"))]
mod dpapi {
    pub fn protect(_plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Err("OS-native secret storage is currently implemented via Windows DPAPI only.".to_string())
    }

    pub fn unprotect(_ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Err("OS-native secret storage is currently implemented via Windows DPAPI only.".to_string())
    }
}

fn load_map(data_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let path = data_dir.join(SECRETS_FILE);
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    let encrypted = fs::read(&path)
        .map_err(|e| format!("Failed to read encrypted secrets file: {}", e))?;
    if encrypted.is_empty() {
        return Ok(BTreeMap::new());
    }
    let plaintext = dpapi::unprotect(&encrypted)?;
    serde_json::from_slice(&plaintext)
        .map_err(|e| format!("Failed to parse decrypted secrets map: {}", e))
}

fn save_map(data_dir: &Path, map: &BTreeMap<String, String>) -> Result<(), String> {
    fs::create_dir_all(data_dir)
        .map_err(|e| format!("Failed to create secret storage dir: {}", e))?;
    let json = serde_json::to_vec(map)
        .map_err(|e| format!("Failed to serialize secrets map: {}", e))?;
    let encrypted = dpapi::protect(&json)?;
    fs::write(data_dir.join(SECRETS_FILE), encrypted)
        .map_err(|e| format!("Failed to write encrypted secrets file: {}", e))
}

pub fn set_secret(data_dir: &Path, key: &str, value: &str) -> Result<(), String> {
    let mut map = load_map(data_dir)?;
    if value.is_empty() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), value.to_string());
    }
    save_map(data_dir, &map)
}

pub fn get_secret(data_dir: &Path, key: &str) -> Result<String, String> {
    let map = load_map(data_dir)?;
    Ok(map.get(key).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_dpapi_secret_roundtrip_and_encrypted_on_disk() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("heimdall-dpapi-test-{}", nanos));
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(get_secret(&dir, "nvd_api_key").unwrap(), "");

        set_secret(&dir, "nvd_api_key", "fake-nvd-12345").unwrap();
        set_secret(&dir, "cloud_api_key", "sk-fake-cloud-67890").unwrap();
        assert_eq!(get_secret(&dir, "nvd_api_key").unwrap(), "fake-nvd-12345");
        assert_eq!(get_secret(&dir, "cloud_api_key").unwrap(), "sk-fake-cloud-67890");

        // Ensure raw encrypted file on disk contains no plaintext secrets.
        let raw = fs::read(dir.join(SECRETS_FILE)).unwrap();
        let raw_lossy = String::from_utf8_lossy(&raw);
        assert!(!raw_lossy.contains("fake-nvd-12345"));
        assert!(!raw_lossy.contains("sk-fake-cloud-67890"));

        // Clearing removes the value.
        set_secret(&dir, "nvd_api_key", "").unwrap();
        assert_eq!(get_secret(&dir, "nvd_api_key").unwrap(), "");
        assert_eq!(get_secret(&dir, "cloud_api_key").unwrap(), "sk-fake-cloud-67890");

        let _ = fs::remove_dir_all(&dir);
    }
}

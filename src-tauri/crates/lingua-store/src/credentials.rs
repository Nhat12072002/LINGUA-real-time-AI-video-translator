//! API keys in the Windows Credential Manager. They are never written anywhere else.

use lingua_types::{AppError, AppResult, ErrorCode, Secret};
use std::collections::HashMap;
use std::ptr;
use std::sync::atomic::{Ordering, compiler_fence};
use std::sync::{Mutex, MutexGuard};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
    CredReadW, CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

pub trait KeyStore: Send + Sync {
    fn get(&self, connection_id: &str) -> AppResult<Option<Secret>>;
    /// Stores the key and replaces an earlier one.
    fn set(&self, connection_id: &str, key: &Secret) -> AppResult<()>;
    /// Fine when there is no key.
    fn delete(&self, connection_id: &str) -> AppResult<()>;
}

/// Generic credentials named `LINGUA/connection/<id>`. They belong to the Windows
/// account and stay on this computer.
pub struct WindowsKeyStore;

/// Windows mixes up calls that run at the same time in several threads: a key that was
/// just saved can be missing, and a deleted one can come back. So only one runs at a time.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static CALLS: Mutex<()> = Mutex::new(());
    CALLS.lock().unwrap_or_else(|e| e.into_inner())
}

impl KeyStore for WindowsKeyStore {
    fn get(&self, connection_id: &str) -> AppResult<Option<Secret>> {
        let name = target_name(connection_id)?;
        let mut found: *mut CREDENTIALW = ptr::null_mut();
        let _turn = one_at_a_time();
        match unsafe { CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut found) } {
            Ok(()) => {}
            Err(e) if is_missing(&e) => return Ok(None),
            Err(e) => return Err(windows_error("read", &e)),
        }
        // Windows owns the memory until `CredFree`, and it is not wiped there.
        let key = unsafe {
            let credential = &*found;
            let blob: &mut [u8] = match credential.CredentialBlob {
                start if start.is_null() => &mut [],
                start => std::slice::from_raw_parts_mut(start, credential.CredentialBlobSize as usize),
            };
            // Text that somebody types into the Credential Manager gets two bytes for each letter.
            let key = std::str::from_utf8(blob).ok().filter(|key| !key.contains('\0')).map(Secret::new);
            wipe(blob);
            CredFree(found.cast());
            key
        };
        match key {
            Some(key) => Ok(Some(key).filter(|k| !k.is_empty())),
            None => Err(AppError::new(ErrorCode::CredentialStore, "The stored API key cannot be read.")
                .with_hint("Another program changed it. Enter the key again.")),
        }
    }

    fn set(&self, connection_id: &str, key: &Secret) -> AppResult<()> {
        check_key(key)?;
        let mut name = target_name(connection_id)?;
        let mut user: Vec<u16> = "LINGUA\0".encode_utf16().collect();
        let blob = key.expose().as_bytes();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            // Windows only reads the blob, so the key needs no second copy in memory.
            CredentialBlob: blob.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        let _turn = one_at_a_time();
        unsafe { CredWriteW(&credential, 0) }.map_err(|e| windows_error("save", &e))
    }

    fn delete(&self, connection_id: &str) -> AppResult<()> {
        let name = target_name(connection_id)?;
        let _turn = one_at_a_time();
        match unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Err(e) if !is_missing(&e) => Err(windows_error("delete", &e)),
            _ => Ok(()),
        }
    }
}

/// Keys in memory, for tests.
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<HashMap<String, Secret>>);

impl MemoryKeyStore {
    fn keys(&self) -> MutexGuard<'_, HashMap<String, Secret>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, connection_id: &str) -> AppResult<Option<Secret>> {
        Ok(self.keys().get(connection_id).cloned())
    }

    fn set(&self, connection_id: &str, key: &Secret) -> AppResult<()> {
        check_key(key)?;
        self.keys().insert(connection_id.to_owned(), key.clone());
        Ok(())
    }

    fn delete(&self, connection_id: &str) -> AppResult<()> {
        self.keys().remove(connection_id);
        Ok(())
    }
}

/// Name of the credential, with the zero that ends a Windows string.
fn target_name(connection_id: &str) -> AppResult<Vec<u16>> {
    // A zero inside would cut the name short and address another credential.
    if connection_id.is_empty() || connection_id.contains('\0') {
        return Err(AppError::new(ErrorCode::InvalidInput, "The connection has no valid id."));
    }
    Ok(format!("LINGUA/connection/{connection_id}\0").encode_utf16().collect())
}

fn check_key(key: &Secret) -> AppResult<()> {
    if key.is_empty() {
        return Err(AppError::new(ErrorCode::InvalidInput, "The API key is empty."));
    }
    if key.expose().len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(AppError::new(ErrorCode::InvalidInput, "The API key is too long.")
            .with_hint("Check that only the key was pasted, without other text."));
    }
    Ok(())
}

fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // A normal write to memory that is freed next could be optimised away.
        unsafe { ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

fn is_missing(error: &windows::core::Error) -> bool {
    error.code() == ERROR_NOT_FOUND.to_hresult()
}

fn windows_error(doing: &str, error: &windows::core::Error) -> AppError {
    tracing::warn!("the credential manager could not {doing} a key: 0x{:08X}", error.code().0);
    AppError::new(ErrorCode::CredentialStore, format!("Windows could not {doing} the API key."))
        .with_hint(format!("Check that the Credential Manager of Windows works. (0x{:08X})", error.code().0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, testing::TempFolder};
    use lingua_types::{Connection, ConnectionStatus, ProviderKind, ServiceModels, Settings};

    /// An id that nobody else uses. Its credential is removed also when the test fails.
    struct TestId(String);

    impl TestId {
        fn new() -> Self {
            Self(format!("test-{}", uuid::Uuid::now_v7()))
        }
    }

    impl Drop for TestId {
        fn drop(&mut self) {
            let _ = WindowsKeyStore.delete(&self.0);
        }
    }

    fn read(store: &dyn KeyStore, id: &str) -> Option<String> {
        store.get(id).unwrap().map(|k| k.expose().to_owned())
    }

    #[test]
    fn both_stores_keep_replace_and_forget_a_key() {
        let stores: [&dyn KeyStore; 2] = [&WindowsKeyStore, &MemoryKeyStore::default()];
        for store in stores {
            let (id, other) = (TestId::new(), TestId::new());
            assert_eq!(read(store, &id.0), None);
            store.delete(&id.0).unwrap();
            store.set(&id.0, &Secret::new("sk-first")).unwrap();
            store.set(&id.0, &Secret::new("schlüssel-鍵")).unwrap();
            assert_eq!(read(store, &id.0).as_deref(), Some("schlüssel-鍵"));
            assert_eq!(read(store, &other.0), None);
            store.delete(&id.0).unwrap();
            assert_eq!(read(store, &id.0), None);
        }
    }

    #[test]
    fn keys_of_every_possible_length_fit_and_others_are_refused() {
        let stores: [&dyn KeyStore; 2] = [&WindowsKeyStore, &MemoryKeyStore::default()];
        for store in stores {
            let id = TestId::new();
            let longest = "k".repeat(2560);
            store.set(&id.0, &Secret::new(longest.as_str())).unwrap();
            assert!(read(store, &id.0) == Some(longest.clone()));
            for bad in [String::from(" "), longest.clone() + "k"] {
                let error = store.set(&id.0, &Secret::new(bad)).unwrap_err();
                assert_eq!(error.code, ErrorCode::InvalidInput);
                assert!(!format!("{error:?}").contains("kkk"));
            }
            assert!(read(store, &id.0) == Some(longest));
        }
    }

    #[test]
    fn a_key_that_somebody_edited_in_windows_is_not_used() {
        let id = TestId::new();
        WindowsKeyStore.set(&id.0, &Secret::new("s\0k\0-\0a\0b\0")).unwrap();
        let error = WindowsKeyStore.get(&id.0).unwrap_err();
        assert_eq!(error.message, "The stored API key cannot be read.");
    }

    #[test]
    fn keys_are_safe_when_several_threads_use_the_store() {
        let work = || {
            let ids: Vec<_> = (0..8).map(|_| TestId::new()).collect();
            for id in &ids {
                WindowsKeyStore.set(&id.0, &Secret::new(id.0.as_str())).unwrap();
                assert_eq!(read(&WindowsKeyStore, &id.0), Some(id.0.clone()));
                WindowsKeyStore.delete(&id.0).unwrap();
            }
            ids
        };
        let ids: Vec<TestId> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
            threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        // Without the lock some of the deleted keys are back by now.
        assert!(ids.iter().all(|id| read(&WindowsKeyStore, &id.0).is_none()));
    }

    #[test]
    fn an_id_cannot_address_another_credential() {
        for id in ["", "a\0b"] {
            assert_eq!(WindowsKeyStore.get(id).unwrap_err().code, ErrorCode::InvalidInput);
        }
    }

    #[test]
    fn the_wipe_leaves_nothing() {
        let mut bytes = *b"sk-secret";
        wipe(&mut bytes);
        assert_eq!(bytes, [0; 9]);
    }

    #[test]
    fn a_key_never_reaches_the_database_file() {
        let folder = TempFolder::new();
        let store = Store::open(&folder.path().join("lingua.db")).unwrap().store;
        let id = TestId::new();
        let key = "sk-never-in-a-file-0123456789";
        WindowsKeyStore.set(&id.0, &Secret::new(key)).unwrap();
        let connection = Connection {
            id: id.0.clone(),
            kind: ProviderKind::OpenAi,
            name: "OpenAI".into(),
            endpoint: None,
            region: None,
            timeout_ms: 20_000,
            max_retries: 2,
            models: ServiceModels::default(),
            has_key: WindowsKeyStore.get(&id.0).unwrap().is_some(),
            builtin: false,
            status: ConnectionStatus::Unknown,
            status_message: None,
            checked_at: None,
        };
        store.save_connection(&connection).unwrap();
        store.set_connection_status(&id.0, ConnectionStatus::Ready, Some("Connected."), 1).unwrap();
        store.save_settings(&Settings::default()).unwrap();
        // The id proves that the search looks at the right files, before and after closing.
        assert!(folder.contains(&id.0) && !folder.contains(key));
        drop(store);
        assert!(folder.contains(&id.0) && !folder.contains(key));
        assert_eq!(read(&WindowsKeyStore, &id.0).as_deref(), Some(key));
    }
}

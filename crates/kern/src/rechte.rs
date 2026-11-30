// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Rechte an den Dateien eines Werkzeugs (Tresor, SSH-Schlüssel, Datenordner).
//!
//! Unix kennt Modus-Bits: Ordner 0700, Dateien 0600 ([`setzen`]). Windows kennt
//! sie nicht; dort gilt eine **DACL ohne Vererbung**, in der nur die SID des
//! aktuellen Benutzers steht ([`nur_benutzer`]). Ohne diese DACL entscheidet die
//! geerbte Rechtefolge des Benutzerprofils – bei umgeleiteten oder geröteten
//! Profilen zu viel.
//!
//! Die Umsetzung ist dieselbe wie im Client (`crates/client/src/rechte.rs` in
//! mcp-quiver): `SetNamedSecurityInfoW`, kein externes Programm, kein C.

use std::path::Path;

/// Setzt die Rechte eines Ordners oder einer Datei.
///
/// `modus` gilt nur auf Unix (etwa `0o700` für Ordner, `0o600` für Dateien);
/// unter Windows wird stattdessen die DACL gesetzt.
pub fn setzen(pfad: &Path, modus: u32) -> std::io::Result<()> {
    setzen_impl(pfad, modus)
}

#[cfg(unix)]
fn setzen_impl(pfad: &Path, modus: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(pfad, std::fs::Permissions::from_mode(modus))
}

#[cfg(windows)]
fn setzen_impl(pfad: &Path, _modus: u32) -> std::io::Result<()> {
    windows_dacl::nur_benutzer(pfad)
}

#[cfg(all(not(unix), not(windows)))]
fn setzen_impl(_pfad: &Path, _modus: u32) -> std::io::Result<()> {
    Ok(())
}

/// Steht in der DACL nur der aktuelle Benutzer – und keine Vererbung?
///
/// Gibt es nur unter Windows; auf allen anderen Systemen sagt der Dateimodus,
/// was gilt.
#[cfg(windows)]
pub fn nur_eigentuemer(pfad: &Path) -> std::io::Result<bool> {
    windows_dacl::nur_eigentuemer(pfad)
}

/// Unter Windows: eine DACL nur für den aktuellen Benutzer, Vererbung aus.
#[cfg(windows)]
mod windows_dacl {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, ERROR_SUCCESS, HANDLE};
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        AclSizeInformation, AddAccessAllowedAceEx, GetAce, GetAclInformation, GetLengthSid,
        GetTokenInformation, InitializeAcl, TokenUser, ACCESS_ALLOWED_ACE, ACL, ACL_REVISION,
        ACL_SIZE_INFORMATION, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSID,
        TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// Voller Zugriff für den Benutzer (Dateien und Ordner).
    const FILE_ALL_ACCESS: u32 = 0x001F_01FF;

    fn breit(pfad: &Path) -> Vec<u16> {
        OsStr::new(pfad)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn fehler() -> std::io::Error {
        std::io::Error::last_os_error()
    }

    /// Die SID des aktuellen Benutzers (in einem Puffer, den der Aufrufer hält).
    fn benutzer_sid() -> std::io::Result<Vec<u8>> {
        let mut token: HANDLE = std::ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(fehler());
        }
        let mut laenge: u32 = 0;
        unsafe {
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut laenge);
        }
        if laenge == 0 {
            unsafe { CloseHandle(token) };
            return Err(fehler());
        }
        let mut puffer = vec![0u8; laenge as usize];
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                puffer.as_mut_ptr().cast(),
                laenge,
                &mut laenge,
            )
        } != 0;
        unsafe { CloseHandle(token) };
        if !ok {
            return Err(fehler());
        }
        // Die SID liegt im Puffer; sie muss nur so lange leben wie der Aufruf.
        let benutzer = unsafe { &*(puffer.as_ptr() as *const TOKEN_USER) };
        let laenge = unsafe { GetLengthSid(benutzer.User.Sid) } as usize;
        if laenge == 0 {
            return Err(fehler());
        }
        let mut sid = vec![0u8; laenge];
        unsafe {
            std::ptr::copy_nonoverlapping(benutzer.User.Sid as *const u8, sid.as_mut_ptr(), laenge);
        }
        Ok(sid)
    }

    /// Eine DACL setzen, in der nur `sid` steht – ohne Vererbung.
    pub fn nur_benutzer(pfad: &Path) -> std::io::Result<()> {
        let sid = benutzer_sid()?;
        let sid: PSID = sid.as_ptr() as PSID;
        let acl_laenge = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>()
            - std::mem::size_of::<u32>()
            + unsafe { GetLengthSid(sid) } as usize;
        let mut acl_puffer = vec![0u8; acl_laenge];
        let acl = acl_puffer.as_mut_ptr() as *mut ACL;
        if unsafe { InitializeAcl(acl, acl_laenge as u32, ACL_REVISION) } == 0 {
            return Err(fehler());
        }
        // Ein Ordner gibt den Eintrag an alles darin weiter (Dateien und
        // Unterordner). Ohne Vererbung verlören Dateien, die schon im Ordner
        // liegen, ihre geerbten Rechte – und wären danach unlesbar.
        let vererbung = if pfad.is_dir() {
            windows_sys::Win32::Security::OBJECT_INHERIT_ACE
                | windows_sys::Win32::Security::CONTAINER_INHERIT_ACE
        } else {
            0
        };
        if unsafe { AddAccessAllowedAceEx(acl, ACL_REVISION, vererbung, FILE_ALL_ACCESS, sid) } == 0
        {
            return Err(fehler());
        }
        let name = breit(pfad);
        let status = unsafe {
            SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                acl,
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(status as i32));
        }
        Ok(())
    }

    /// Steht in der DACL nur der aktuelle Benutzer – und keine Vererbung?
    pub fn nur_eigentuemer(pfad: &Path) -> std::io::Result<bool> {
        let sid = benutzer_sid()?;
        let sid: PSID = sid.as_ptr() as PSID;
        let mut acl: *mut ACL = std::ptr::null_mut();
        let mut deskriptor: *mut std::ffi::c_void = std::ptr::null_mut();
        let name = breit(pfad);
        let status = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut acl,
                std::ptr::null_mut(),
                &mut deskriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(status as i32));
        }
        let ergebnis = unsafe { acl_nur_sid(acl, sid) };
        unsafe { LocalFree(deskriptor) };
        Ok(ergebnis)
    }

    /// Gehört jede erlaubende ACE in dieser DACL dem Benutzer?
    unsafe fn acl_nur_sid(acl: *const ACL, sid: PSID) -> bool {
        if acl.is_null() {
            // Keine DACL: es entscheidet allein der Eigentümer.
            return true;
        }
        let mut info = std::mem::zeroed::<ACL_SIZE_INFORMATION>();
        if GetAclInformation(
            acl,
            (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        ) == 0
        {
            return false;
        }
        for nummer in 0..info.AceCount {
            let mut ace: *mut std::ffi::c_void = std::ptr::null_mut();
            if GetAce(acl, nummer, &mut ace) == 0 || ace.is_null() {
                return false;
            }
            let kopf = ace as *const ACCESS_ALLOWED_ACE;
            if u32::from((*kopf).Header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                // Verweigernde oder unbekannte ACEs sind keine Erlaubnis.
                continue;
            }
            let ace_sid = std::ptr::addr_of!((*kopf).SidStart) as PSID;
            if windows_sys::Win32::Security::EqualSid(ace_sid, sid) == 0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows: Dateien, die schon im Ordner liegen, bleiben lesbar, wenn der
    /// Ordner nachträglich „nur der Benutzer“ bekommt (vererbbarer Eintrag).
    #[cfg(windows)]
    #[test]
    fn eine_vorhandene_datei_bleibt_nach_den_ordnerrechten_lesbar() {
        let wurzel = tempfile::tempdir().expect("Ordner");
        let ordner = wurzel.path().join("vorhanden");
        std::fs::create_dir_all(ordner.join("unter")).expect("Ordner");
        std::fs::write(ordner.join("tresor.json"), b"inhalt").expect("Datei");
        std::fs::write(ordner.join("unter").join("datei"), b"tief").expect("Datei");
        setzen(&ordner, 0o700).expect("Rechte");
        assert_eq!(
            std::fs::read(ordner.join("tresor.json")).expect("lesbar"),
            b"inhalt"
        );
        assert_eq!(
            std::fs::read(ordner.join("unter").join("datei")).expect("lesbar"),
            b"tief"
        );
        std::fs::write(ordner.join("tresor.json"), b"neu").expect("schreibbar");
        std::fs::rename(ordner.join("tresor.json"), ordner.join("tresor.json.alt"))
            .expect("umbenennbar");
    }

    /// Unter Unix: Ordner 0700, Datei 0600.
    #[cfg(unix)]
    #[test]
    fn unix_setzt_die_modus_bits() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let ordner = temp.path().join("daten");
        std::fs::create_dir_all(&ordner).unwrap();
        setzen(&ordner, 0o700).unwrap();
        assert_eq!(
            std::fs::metadata(&ordner).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let datei = ordner.join("tresor.json");
        std::fs::write(&datei, b"{}").unwrap();
        setzen(&datei, 0o600).unwrap();
        assert_eq!(
            std::fs::metadata(&datei).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    /// Unter Windows: nach dem Setzen nennt die DACL nur den Benutzer – für
    /// Ordner und Datei (dieselbe Prüfung wie im Client).
    #[cfg(windows)]
    #[test]
    fn windows_setzt_eine_dacl_nur_fuer_den_benutzer() {
        let temp = tempfile::tempdir().unwrap();
        let ordner = temp.path().join("daten");
        std::fs::create_dir_all(&ordner).unwrap();
        setzen(&ordner, 0o700).unwrap();
        assert!(
            nur_eigentuemer(&ordner).expect("prüfbar"),
            "der Ordner gehört nur dem Benutzer"
        );
        let datei = ordner.join("tresor.json");
        std::fs::write(&datei, b"{}").unwrap();
        setzen(&datei, 0o600).unwrap();
        assert!(
            nur_eigentuemer(&datei).expect("prüfbar"),
            "die Datei gehört nur dem Benutzer"
        );
    }
}

//! O que o app pede diretamente ao Windows.

use std::{
    ffi::OsStr,
    fs::OpenOptions,
    io,
    mem::size_of_val,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    process::Child,
    ptr::{null, null_mut},
    sync::OnceLock,
};

use tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID;
use windows_sys::Win32::{
    Foundation::HWND,
    Storage::FileSystem::{FILE_SHARE_READ, GetDiskFreeSpaceExW},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
        LibraryLoader::GetModuleHandleW,
        Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState},
    },
    UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, MB_ICONERROR, MB_OK, MessageBoxW,
        SendMessageW, WM_SETICON,
    },
};

/// Faz o programa terminar junto com o app, mesmo se o app for encerrado à força.
pub fn amarrar_ao_app(filho: &Child) {
    static GRUPO: OnceLock<isize> = OnceLock::new();
    let grupo = *GRUPO.get_or_init(|| unsafe {
        let grupo = CreateJobObjectW(null(), null());
        let mut limites: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            grupo,
            JobObjectExtendedLimitInformation,
            (&raw const limites).cast(),
            size_of_val(&limites) as u32,
        );
        grupo as isize
    });
    unsafe { AssignProcessToJobObject(grupo as _, filho.as_raw_handle()) };
}

/// Impede o computador de dormir enquanto esta thread trabalha.
pub fn manter_acordado(sim: bool) {
    let estado = if sim { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    unsafe { SetThreadExecutionState(estado) };
}

/// Uma caixa de aviso do Windows, para quando nem a janela do app abriu.
pub fn avisar(texto: &str) {
    let (texto, titulo) = (para_windows(texto), para_windows("Prosa"));
    unsafe { MessageBoxW(null_mut(), texto.as_ptr(), titulo.as_ptr(), MB_OK | MB_ICONERROR) };
}

/// Põe na janela o ícone desenhado para o tamanho exato da barra de título e da
/// barra de tarefas. O Tauri põe um só, de 32 px, e o Windows borra ao encolher.
pub fn ajustar_icone(janela: HWND, escala: f64) {
    let numero = WINDOWS_APP_ICON_RESOURCE_ID as usize as *const u16;
    for (tipo, lado) in [(ICON_SMALL, 16.0), (ICON_BIG, 24.0)] {
        let lado = (lado * escala).round() as i32;
        unsafe {
            let icone = LoadImageW(GetModuleHandleW(null()), numero, IMAGE_ICON, lado, lado, 0);
            if !icone.is_null() {
                SendMessageW(janela, WM_SETICON, tipo as usize, icone as isize);
            }
        }
    }
}

fn para_windows(texto: impl AsRef<OsStr>) -> Vec<u16> {
    texto.as_ref().encode_wide().chain([0]).collect()
}

/// Bytes livres no disco da pasta.
pub fn espaco_livre(pasta: &Path) -> io::Result<u64> {
    let pasta = para_windows(pasta);
    let mut livres = 0;
    match unsafe { GetDiskFreeSpaceExW(pasta.as_ptr(), &mut livres, null_mut(), null_mut()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(livres),
    }
}

/// Espera o arquivo sair da memória do Windows e ficar mesmo gravado no disco.
pub fn garantir_no_disco(arquivo: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(arquivo)?.sync_all()
}

/// O OBS (ou outro programa) ainda está escrevendo neste arquivo?
pub fn em_gravacao(arquivo: &Path) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let aberto = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(arquivo);
    aberto.is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn percebe_arquivo_ainda_sendo_gravado() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join("a.mkv");
        let escrevendo = std::fs::File::create(&arquivo).unwrap();
        assert!(em_gravacao(&arquivo));
        drop(escrevendo);
        assert!(!em_gravacao(&arquivo));
        assert!(!em_gravacao(&pasta.path().join("nao-existe.mkv")));
    }

    #[test]
    fn mede_o_espaco_livre() {
        assert!(espaco_livre(&std::env::temp_dir()).unwrap() > 0);
        assert!(espaco_livre(Path::new(r"Q:\nao\existe")).is_err());
    }
}

//! What this computer has to run a language model with.

use serde::Serialize;
use std::path::Path;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Sizes are in bytes.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Machine {
    pub processor: String,
    pub memory: u64,
    /// Not in use at the moment.
    pub memory_free: u64,
    /// The largest graphics card that Ollama can use.
    pub graphics: Option<Graphics>,
    /// On the disk where the models are.
    pub disk_free: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Graphics {
    pub name: String,
    pub memory: u64,
}

const NVIDIA: u32 = 0x10DE;
const AMD: u32 = 0x1002;
/// With less memory than this, a card is of no use for a language model.
const SMALLEST_CARD: u64 = 3 << 30;

/// `models` is the folder that the models are kept in, which need not exist yet.
pub fn look(models: &Path) -> Machine {
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure says how large it is, and outlives the call.
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    Machine {
        processor: processor(),
        memory: memory.ullTotalPhys,
        memory_free: memory.ullAvailPhys,
        graphics: graphics(),
        disk_free: disk_free(models),
    }
}

fn graphics() -> Option<Graphics> {
    // SAFETY: the factory and its adapters are counted references that free
    // themselves.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<Graphics> = None;
    for index in 0.. {
        // SAFETY: as above. It fails after the last one.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: only reads from a live adapter.
        let Ok(about) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let memory = about.DedicatedVideoMemory as u64;
        let usable = [NVIDIA, AMD].contains(&about.VendorId) && memory >= SMALLEST_CARD;
        if usable && best.as_ref().is_none_or(|b| memory > b.memory) {
            let name = String::from_utf16_lossy(&about.Description);
            best = Some(Graphics {
                name: name.trim_end_matches('\0').trim().to_owned(),
                memory,
            });
        }
    }
    best
}

fn disk_free(path: &Path) -> u64 {
    let Some(there) = path.ancestors().find(|p| p.is_dir()) else {
        return 0;
    };
    let mut free = 0;
    // SAFETY: the path and the number outlive the call.
    let _ = unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(there.as_os_str()),
            Some(&mut free),
            None,
            None,
        )
    };
    free
}

fn processor() -> String {
    let mut name = [0u16; 128];
    let mut size = size_of_val(&name) as u32;
    // SAFETY: Windows writes at most `size` bytes into `name`.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(name.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return String::new();
    }
    let name = String::from_utf16_lossy(&name);
    name.split('\0').next().unwrap_or_default().trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_this_computer() {
        let here = look(Path::new("C:\\no such folder\\models"));
        assert!(here.memory > 1 << 30 && here.memory_free < here.memory);
        assert!(here.disk_free > 0 && !here.processor.is_empty());
        println!("{here:?}");
    }
}

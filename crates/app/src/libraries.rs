//! Where Windows takes the libraries this program is linked with: from its own folder alone, never
//! from beside the program, where a download could have put one of the same name. It matters
//! most for the copy that is given an administrator's rights (`teto_core::platform::firewall`).
//!
//! Windows reads it in the program's file, before anything runs, so it cannot be asked for by a
//! call. The linker looks for it under this very name.

/// Only the folder of Windows itself, `LOAD_LIBRARY_SEARCH_SYSTEM32`.
const SYSTEM_ONLY: u16 = 0x800;
/// The size of the structure that holds the choice, for 64 bits, as of Windows 10.
const SIZE: usize = 320;

/// `IMAGE_LOAD_CONFIG_DIRECTORY64` as far as it is used: everything else is left at nothing.
#[repr(C, align(8))]
pub struct LoadConfig {
    size: u32,
    before: [u8; 74],
    dependent_load_flags: u16,
    after: [u8; SIZE - 80],
}

const _: () = assert!(size_of::<LoadConfig>() == SIZE);
const _: () = assert!(std::mem::offset_of!(LoadConfig, dependent_load_flags) == 78);

// SAFETY: nothing else has this name, which only the linker looks for.
#[unsafe(export_name = "_load_config_used")]
#[used]
pub static LOAD_CONFIG: LoadConfig = LoadConfig {
    size: SIZE as u32,
    before: [0; 74],
    dependent_load_flags: SYSTEM_ONLY,
    after: [0; SIZE - 80],
};

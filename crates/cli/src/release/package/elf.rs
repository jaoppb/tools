//! The static-link check: an ELF file is statically linked when it asks for no program
//! interpreter (`PT_INTERP`) and needs no shared library (`DT_NEEDED`).

use object::Endianness;
use object::elf::{DT_NEEDED, PT_INTERP};
use object::read::elf::{Dyn, ElfFile32, ElfFile64, FileHeader, ProgramHeader};
use object::{FileKind, ReadRef};

/// Why a binary does not count as statically linked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dynamic {
    /// Not an ELF file.
    NotElf,
    /// An ELF file that cannot be read.
    Unreadable(String),
    /// An ELF file that is dynamically linked.
    Linked(&'static str),
}

impl std::fmt::Display for Dynamic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotElf => f.write_str("is not an ELF binary"),
            Self::Unreadable(error) => write!(f, "cannot be read as ELF ({error})"),
            Self::Linked(why) => write!(f, "is not statically linked ({why})"),
        }
    }
}

/// Checks that `data` is a statically linked ELF file.
///
/// # Errors
///
/// Returns why it is not.
pub fn check_static(data: &[u8]) -> Result<(), Dynamic> {
    match FileKind::parse(data) {
        Ok(FileKind::Elf64) => inspect(ElfFile64::<Endianness>::parse(data)),
        Ok(FileKind::Elf32) => inspect(ElfFile32::<Endianness>::parse(data)),
        _ => Err(Dynamic::NotElf),
    }
}

fn inspect<'data, Elf, R>(
    parsed: object::read::Result<object::read::elf::ElfFile<'data, Elf, R>>,
) -> Result<(), Dynamic>
where
    Elf: FileHeader<Endian = Endianness>,
    R: ReadRef<'data>,
{
    let unreadable = |error: object::Error| Dynamic::Unreadable(error.to_string());
    let file = parsed.map_err(unreadable)?;
    let endian = file.endian();
    let data = file.data();
    for header in file.elf_program_headers() {
        if header.p_type(endian) == PT_INTERP {
            return Err(Dynamic::Linked("it names a program interpreter"));
        }
        if let Some(entries) = header.dynamic(endian, data).map_err(unreadable)?
            && entries.iter().any(|entry| entry.tag(endian) == DT_NEEDED)
        {
            return Err(Dynamic::Linked("it needs shared libraries"));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod fixture {
    pub const PT_LOAD: u32 = 1;
    pub const PT_DYNAMIC: u32 = 2;

    /// A minimal little-endian ELF64 with one program header of `p_type`, and, for a `PT_DYNAMIC`
    /// header, the dynamic entries `dynamic` (tag, value).
    pub fn elf(p_type: u32, dynamic: &[(u64, u64)]) -> Vec<u8> {
        let dyn_bytes: Vec<u8> = dynamic
            .iter()
            .chain(&[(0, 0)])
            .flat_map(|(tag, value)| [tag.to_le_bytes(), value.to_le_bytes()].concat())
            .collect();
        let offset = 64u64 + 56;
        let mut out = Vec::new();
        out.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&2u16.to_le_bytes()); // e_type EXEC
        out.extend_from_slice(&62u16.to_le_bytes()); // e_machine
        out.extend_from_slice(&1u32.to_le_bytes()); // e_version
        out.extend_from_slice(&0u64.to_le_bytes()); // e_entry
        out.extend_from_slice(&64u64.to_le_bytes()); // e_phoff
        out.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
        out.extend_from_slice(&0u32.to_le_bytes()); // e_flags
        out.extend_from_slice(&64u16.to_le_bytes()); // e_ehsize
        out.extend_from_slice(&56u16.to_le_bytes()); // e_phentsize
        out.extend_from_slice(&1u16.to_le_bytes()); // e_phnum
        out.extend_from_slice(&64u16.to_le_bytes()); // e_shentsize
        out.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
        out.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx
        out.extend_from_slice(&p_type.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // p_flags
        out.extend_from_slice(&offset.to_le_bytes()); // p_offset
        out.extend_from_slice(&0u64.to_le_bytes()); // p_vaddr
        out.extend_from_slice(&0u64.to_le_bytes()); // p_paddr
        out.extend_from_slice(&(dyn_bytes.len() as u64).to_le_bytes()); // p_filesz
        out.extend_from_slice(&(dyn_bytes.len() as u64).to_le_bytes()); // p_memsz
        out.extend_from_slice(&8u64.to_le_bytes()); // p_align
        out.extend_from_slice(&dyn_bytes);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::fixture::{PT_DYNAMIC, PT_LOAD, elf};

    #[test]
    fn a_binary_without_interpreter_or_libraries_is_static() {
        assert_eq!(check_static(&elf(PT_LOAD, &[])), Ok(()));
        assert_eq!(check_static(&elf(PT_DYNAMIC, &[(14, 0)])), Ok(())); // DT_SONAME only
    }

    #[test]
    fn an_interpreter_makes_a_binary_dynamic() {
        assert!(matches!(
            check_static(&elf(PT_INTERP.0, &[])),
            Err(Dynamic::Linked(_))
        ));
    }

    #[test]
    fn a_needed_library_makes_a_binary_dynamic() {
        assert!(matches!(
            check_static(&elf(PT_DYNAMIC, &[(DT_NEEDED.0 as u64, 1)])),
            Err(Dynamic::Linked(_))
        ));
    }

    #[test]
    fn other_files_are_not_elf() {
        assert_eq!(check_static(b"#!/bin/sh\n"), Err(Dynamic::NotElf));
        assert_eq!(check_static(b""), Err(Dynamic::NotElf));
    }
}

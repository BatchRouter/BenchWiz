use crate::{
    AppResult, Benchmark, Sampling,
    progress::{Progress, checkpoint},
    report::nanos,
};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::time::Instant;

const MIB: usize = 1024 * 1024;

pub fn measure(
    directory: Option<&Path>,
    size_mib: u32,
    sampling: Sampling,
    progress: Option<&Progress>,
) -> AppResult<Vec<Benchmark>> {
    checkpoint(progress)?;
    let bytes = size_mib as usize * MIB;
    let default_directory = std::env::temp_dir();
    let directory = directory.unwrap_or(&default_directory);
    // Keep ownership of the handle throughout. The tempfile is unnamed or
    // delete-on-close according to the host OS.
    let mut file = tempfile::tempfile_in(directory)
        .map_err(|error| format!("cannot create a temporary file in {directory:?}: {error}"))?;
    // A memory filesystem syncs to RAM, so its rates say nothing about a disk.
    let place = if in_memory(directory) {
        " (in memory, not a disk)"
    } else {
        ""
    };
    let data = fixture(bytes, progress)?;
    let mut read_buffer = vec![0; MIB];
    let mut writes = Vec::with_capacity(sampling.repeat as usize);
    let mut reads = Vec::with_capacity(sampling.repeat as usize);

    sampling.run_rounds(|round, record| {
        let (write, read) =
            measure_pair(&mut file, &data, &mut read_buffer, progress).map_err(|error| {
                let (phase, number) = sampling.phase(round);
                format!("temporary-file I/O in {directory:?} failed in {phase} {number}: {error}")
            })?;
        if record {
            writes.push(write);
            reads.push(read);
        }
        if let Some(progress) = progress {
            progress.advance();
        }
        Ok(())
    })?;

    Ok(vec![
        Benchmark::new(
            format!("Sequential write + sync{place}"),
            writes,
            Some(bytes),
        ),
        Benchmark::new(
            format!("Sequential read (after write){place}"),
            reads,
            Some(bytes),
        ),
    ])
}

#[cfg(target_os = "linux")]
fn in_memory(directory: &Path) -> bool {
    use nix::sys::statfs::{FsType, TMPFS_MAGIC, statfs};
    // The kernel's magic number for ramfs.
    const RAMFS_MAGIC: FsType = FsType(0x8584_58f6_u32 as _);
    statfs(directory).is_ok_and(|stat| [TMPFS_MAGIC, RAMFS_MAGIC].contains(&stat.filesystem_type()))
}

#[cfg(not(target_os = "linux"))]
fn in_memory(_directory: &Path) -> bool {
    false
}

fn measure_pair(
    file: &mut File,
    data: &[u8],
    read_buffer: &mut [u8],
    progress: Option<&Progress>,
) -> io::Result<(u64, u64)> {
    checkpoint(progress)?;
    file.set_len(0)?;
    file.rewind()?;
    let write_start = Instant::now();
    for chunk in data.chunks(MIB) {
        checkpoint(progress)?;
        file.write_all(chunk)?;
    }
    checkpoint(progress)?;
    file.sync_data()?;
    let write = nanos(write_start.elapsed());

    file.rewind()?;
    let read_start = Instant::now();
    for _ in data.chunks(MIB) {
        checkpoint(progress)?;
        file.read_exact(read_buffer)?;
    }
    let read = nanos(read_start.elapsed());
    Ok((write, read))
}

fn fixture(bytes: usize, progress: Option<&Progress>) -> io::Result<Vec<u8>> {
    // xorshift64 with a fixed, nonzero seed makes the fixture reproducible.
    let mut state = 0x8c3c_010c_b475_4c9du64;
    let mut data = Vec::with_capacity(bytes);
    for _ in 0..bytes / MIB {
        checkpoint(progress)?;
        for _ in 0..MIB / 8 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            data.extend_from_slice(&state.to_le_bytes());
        }
    }
    Ok(data)
}

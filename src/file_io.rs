use crate::{AppResult, Benchmark, Sampling, report::nanos};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::time::Instant;

const MIB: usize = 1024 * 1024;

pub fn measure(
    directory: Option<&Path>,
    size_mib: u32,
    sampling: Sampling,
) -> AppResult<Vec<Benchmark>> {
    let bytes = size_mib as usize * MIB;
    let default_directory = std::env::temp_dir();
    let directory = directory.unwrap_or(&default_directory);
    // Keep ownership of the handle throughout. The tempfile is unnamed or
    // delete-on-close according to the host OS.
    let mut file = tempfile::tempfile_in(directory)
        .map_err(|error| format!("cannot create a temporary file in {directory:?}: {error}"))?;
    let data = fixture(bytes);
    let mut read_buffer = vec![0; MIB];
    let mut writes = Vec::with_capacity(sampling.repeat as usize);
    let mut reads = Vec::with_capacity(sampling.repeat as usize);

    sampling.run_rounds(|round, record| {
        let (write, read) = measure_pair(&mut file, &data, &mut read_buffer).map_err(|error| {
            let (phase, number) = sampling.phase(round);
            format!("temporary-file I/O in {directory:?} failed in {phase} {number}: {error}")
        })?;
        if record {
            writes.push(write);
            reads.push(read);
        }
        Ok(())
    })?;

    Ok(vec![
        Benchmark::new("Sequential write + sync".into(), writes, Some(bytes)),
        Benchmark::new("Sequential read (after write)".into(), reads, Some(bytes)),
    ])
}

fn measure_pair(file: &mut File, data: &[u8], read_buffer: &mut [u8]) -> io::Result<(u64, u64)> {
    file.set_len(0)?;
    file.rewind()?;
    let write_start = Instant::now();
    for chunk in data.chunks(MIB) {
        file.write_all(chunk)?;
    }
    file.sync_data()?;
    let write = nanos(write_start.elapsed());

    file.rewind()?;
    let read_start = Instant::now();
    for _ in data.chunks(MIB) {
        file.read_exact(read_buffer)?;
    }
    let read = nanos(read_start.elapsed());
    Ok((write, read))
}

fn fixture(bytes: usize) -> Vec<u8> {
    // xorshift64 with a fixed, nonzero seed makes the fixture reproducible.
    let mut state = 0x8c3c_010c_b475_4c9du64;
    let mut data = vec![0; bytes];
    for word in data.chunks_exact_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        word.copy_from_slice(&state.to_le_bytes());
    }
    data
}

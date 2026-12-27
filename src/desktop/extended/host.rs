use super::{Meter, Test};
use std::hint::black_box;
use std::io::{self, Read, Seek, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

fn rand(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn timed(
    m: &Meter,
    units: f64,
    limit: usize,
    mut batch: impl FnMut() -> io::Result<()>,
) -> Result<f64, String> {
    m.check()?;
    batch().map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last = Duration::ZERO;
    for i in 1..=limit {
        m.check()?;
        batch().map_err(|e| e.to_string())?;
        let elapsed = start.elapsed();
        let fraction = (elapsed.as_secs_f32() / 3.).max(i as f32 / limit as f32);
        if fraction >= 1. || elapsed - last >= Duration::from_millis(80) {
            let rate = units * i as f64 / elapsed.as_secs_f64();
            m.update(fraction, rate);
            if fraction >= 1. {
                return Ok(rate);
            }
            last = elapsed;
        }
    }
    Err("No samples".into())
}

pub(super) fn measure(test: Test, m: &Meter) -> Result<(f64, String), String> {
    let mut seed = 0x9fe0_37b1;
    let (rate, info) = match test {
        Test::Compress => {
            use flate2::{Compression, write::DeflateEncoder};
            let mut data = vec![0u8; 1024 * 1024];
            for (i, b) in data.iter_mut().enumerate() {
                *b = if i % 4096 < 1024 {
                    rand(&mut seed) as u8
                } else {
                    ((i / 64 + i % 127) % 256) as u8
                };
            }
            let mut out = Vec::with_capacity(data.len());
            let rate = timed(m, data.len() as f64 / 1e6, usize::MAX, || {
                out.clear();
                let mut encoder = DeflateEncoder::new(&mut out, Compression::fast());
                encoder.write_all(black_box(&data))?;
                encoder.finish()?;
                black_box(&out);
                Ok(())
            })?;
            let mut decoded = Vec::new();
            flate2::read::DeflateDecoder::new(out.as_slice())
                .read_to_end(&mut decoded)
                .map_err(|e| e.to_string())?;
            if decoded != data {
                return Err("Round-trip verification failed".into());
            }
            (rate, "CPU · single-thread DEFLATE · verified round trip")
        }
        Test::Audio => {
            let input: Vec<_> = (0..65536 + 127)
                .map(|_| (rand(&mut seed) as f32 / u32::MAX as f32) - 0.5)
                .collect();
            let weights: [f32; 128] =
                std::array::from_fn(|i| (-0.027 * i as f32).exp() * (0.11 * i as f32).cos());
            let mut output = vec![0f32; 65536];
            let rate = timed(m, 65536. / 1e6, usize::MAX, || {
                output.fill(0.);
                for (i, &w) in black_box(&weights).iter().enumerate() {
                    for (dst, src) in output.iter_mut().zip(&input[i..]) {
                        *dst += w * src;
                    }
                }
                black_box(&output);
                Ok(())
            })?;
            (
                rate,
                "CPU · 128 filter taps per output sample · no sound playback",
            )
        }
        Test::Cache => {
            let mut chain: Vec<u32> = (0..4096).collect();
            for i in 1..chain.len() {
                let j = rand(&mut seed) as usize % i;
                chain.swap(i, j);
            }
            let mut index = 0;
            let rate = timed(m, 65536. / 1e6, usize::MAX, || {
                for _ in 0..65536 {
                    index = chain[index as usize];
                }
                black_box(index);
                Ok(())
            })?;
            (rate, "CPU · single dependent chain · 16 KiB")
        }
        Test::RandomWrite => {
            let mut file = tempfile::tempfile().map_err(|e| e.to_string())?;
            let mut block = [0u8; 4096];
            for b in &mut block {
                *b = rand(&mut seed) as u8;
            }
            for _ in 0..4096 {
                file.write_all(&block).map_err(|e| e.to_string())?;
            }
            file.sync_data().map_err(|e| e.to_string())?;
            let rate = timed(m, 1., 8191, || {
                let offset = (rand(&mut seed) % 4096) as u64 * 4096;
                block[..4].copy_from_slice(&rand(&mut seed).to_le_bytes());
                file.seek(io::SeekFrom::Start(offset))?;
                file.write_all(&block)?;
                file.sync_data()
            })?;
            (
                rate,
                "System temp drive · 16 MiB file · OS data flush after each write",
            )
        }
        Test::Loopback => (
            loopback(m).map_err(|e| e.to_string())?,
            "IPv4 loopback · 64-byte echo · excludes the physical network adapter",
        ),
        _ => return Err("Unknown test".into()),
    };
    Ok((rate, info.into()))
}

fn loopback(m: &Meter) -> io::Result<f64> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let timeout = Duration::from_secs(2);
    let mut client = TcpStream::connect_timeout(&listener.local_addr()?, timeout)?;
    let (mut server, peer) = listener.accept()?;
    if peer != client.local_addr()? {
        return Err(io::Error::other("Unexpected peer"));
    }
    drop(listener);
    for stream in [&client, &server] {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
    }
    let mut packet = [0x52u8; 64];
    let mut response = [0; 64];
    timed(m, 128., usize::MAX, || {
        for _ in 0..128 {
            packet[0] = packet[0].wrapping_add(1_u8);
            client.write_all(&packet)?;
            server.read_exact(&mut response)?;
            server.write_all(&response)?;
            client.read_exact(&mut response)?;
            if response != packet {
                return Err(io::Error::other("Loopback mismatch"));
            }
        }
        Ok(())
    })
    .map_err(io::Error::other)
}
